use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{bad_request, conflict, forbidden, not_found, unprocessable, AppResult};
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{color_name_key, is_valid_employee_no};
use crate::audit;

// ---------------------------------------------------------------------------
// 基础资料类型映射（白名单，禁止将用户输入直接拼入 SQL）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct KindMeta {
    table: &'static str,
    label: &'static str,
    mutable_code: bool, // 编号是否允许变更（旧编号永久保留）
}

fn kind_meta(kind: &str) -> AppResult<KindMeta> {
    let meta = match kind {
        "styles" => KindMeta { table: "styles", label: "款号", mutable_code: true },
        "colors" => KindMeta { table: "colors", label: "颜色", mutable_code: true },
        "sizes" => KindMeta { table: "sizes", label: "尺码", mutable_code: true },
        "processes" => KindMeta { table: "processes", label: "工序", mutable_code: true },
        "materials" => KindMeta { table: "materials", label: "物料", mutable_code: true },
        "warehouses" => KindMeta { table: "warehouses", label: "仓库", mutable_code: false },
        "suppliers" => KindMeta { table: "suppliers", label: "供应商", mutable_code: false },
        "customers" => KindMeta { table: "customers", label: "客户", mutable_code: true },
        "outsource_partners" => KindMeta { table: "outsource_partners", label: "外协加工方", mutable_code: false },
        "groups" => KindMeta { table: "groups", label: "组别", mutable_code: true },
        _ => return Err(bad_request(format!("未知基础资料类型: {kind}"))),
    };
    Ok(meta)
}

fn require_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.masterdata_write {
        Ok(())
    } else {
        Err(forbidden("无权维护基础资料"))
    }
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateReq {
    pub code: String,
    pub name: Option<String>,
    pub sort_order: Option<i32>,
    pub unit: Option<String>,
    pub is_main: Option<bool>,
    pub contact: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateReq {
    pub code: Option<String>,
    pub name: Option<String>,
    pub sort_order: Option<i32>,
    pub unit: Option<String>,
    pub is_main: Option<bool>,
    pub contact: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub remark: Option<String>,
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct StatusReq {
    pub is_active: bool,
    pub version: Option<i32>,
}

async fn fetch_json(conn: &mut sqlx::PgConnection, table: &str, id: Uuid) -> AppResult<Value> {
    let sql = format!("SELECT to_jsonb(t.*) AS j FROM {table} t WHERE id = $1");
    let v: Option<Value> = sqlx::query_scalar(&sql).bind(id).fetch_optional(conn).await?;
    v.ok_or_else(|| not_found("记录不存在"))
}

async fn reserve_code(
    conn: &mut sqlx::PgConnection,
    entity_type: &str,
    code: &str,
    owner: Uuid,
) -> AppResult<()> {
    let inserted = sqlx::query(
        "INSERT INTO reserved_codes (entity_type, code, owner_id) VALUES ($1,$2,$3)
         ON CONFLICT (entity_type, code) DO NOTHING",
    )
    .bind(entity_type)
    .bind(code)
    .bind(owner)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Err(conflict(format!("编号 {code} 已被历史档案占用，不得重复使用")));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 列表
// ---------------------------------------------------------------------------

pub async fn list_kind(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Path(kind): Path<String>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Page<Value>>> {
    let meta = kind_meta(&kind)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let keyword = q.keyword.map(|k| format!("%{}%", k.trim()));

    let count_sql = format!(
        "SELECT count(*) FROM {} WHERE ($1::text IS NULL OR code ILIKE $1 OR name ILIKE $1)
         AND ($2::bool IS NULL OR is_active = $2)",
        meta.table
    );
    let total: i64 = sqlx::query_scalar(&count_sql)
        .bind(keyword.as_deref())
        .bind(q.is_active)
        .fetch_one(&state.db)
        .await?;

    let list_sql = format!(
        "SELECT to_jsonb(t.*) AS j FROM {} t
         WHERE ($1::text IS NULL OR t.code ILIKE $1 OR t.name ILIKE $1)
           AND ($2::bool IS NULL OR t.is_active = $2)
         ORDER BY t.created_at DESC, t.id
         LIMIT $3 OFFSET $4",
        meta.table
    );
    let items: Vec<Value> = sqlx::query_scalar(&list_sql)
        .bind(keyword.as_deref())
        .bind(q.is_active)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&state.db)
        .await?;

    Ok(Json(Page::new(items, total, page, page_size)))
}

// ---------------------------------------------------------------------------
// 新增
// ---------------------------------------------------------------------------

pub async fn create_kind(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(kind): Path<String>,
    Json(req): Json<CreateReq>,
) -> AppResult<Json<Value>> {
    require_write(&user)?;
    let meta = kind_meta(&kind)?;
    let code = req.code.trim().to_string();
    if code.is_empty() {
        return Err(unprocessable("编号不能为空"));
    }
    let name = req.name.clone().unwrap_or_default();
    let id = Uuid::new_v4();
    let mut tx = state.db.begin().await?;

    // 编号占用校验（历史编号永久保留）
    reserve_code(&mut tx, &kind, &code, id).await?;

    match kind.as_str() {
        "styles" => {
            sqlx::query("INSERT INTO styles (id, code, name, remark) VALUES ($1,$2,$3,$4)")
                .bind(id).bind(&code).bind(&name).bind(req.remark.as_deref().unwrap_or(""))
                .execute(&mut *tx).await?;
        }
        "colors" => {
            let key = color_name_key(&name);
            if key.is_empty() {
                return Err(unprocessable("颜色名称不能为空"));
            }
            sqlx::query("INSERT INTO colors (id, code, name, name_key) VALUES ($1,$2,$3,$4)")
                .bind(id).bind(&code).bind(&name).bind(&key)
                .execute(&mut *tx).await?;
        }
        "sizes" => {
            sqlx::query("INSERT INTO sizes (id, code, name, sort_order) VALUES ($1,$2,$3,$4)")
                .bind(id).bind(&code).bind(&name).bind(req.sort_order.unwrap_or(0))
                .execute(&mut *tx).await?;
        }
        "processes" => {
            sqlx::query("INSERT INTO processes (id, code, name, sort_order) VALUES ($1,$2,$3,$4)")
                .bind(id).bind(&code).bind(&name).bind(req.sort_order.unwrap_or(0))
                .execute(&mut *tx).await?;
        }
        "materials" => {
            let unit = req.unit.clone().unwrap_or_default();
            if unit.trim().is_empty() {
                return Err(unprocessable("材料必须填写基础计量单位"));
            }
            sqlx::query("INSERT INTO materials (id, code, name, unit, remark) VALUES ($1,$2,$3,$4,$5)")
                .bind(id).bind(&code).bind(&name).bind(&unit).bind(req.remark.as_deref().unwrap_or(""))
                .execute(&mut *tx).await?;
        }
        "warehouses" => {
            let is_main = req.is_main.unwrap_or(false);
            if is_main {
                sqlx::query("UPDATE warehouses SET is_main=FALSE WHERE is_main=TRUE")
                    .execute(&mut *tx).await?;
            }
            sqlx::query("INSERT INTO warehouses (id, code, name, is_main) VALUES ($1,$2,$3,$4)")
                .bind(id).bind(&code).bind(&name).bind(is_main)
                .execute(&mut *tx).await?;
        }
        "suppliers" => {
            sqlx::query(
                "INSERT INTO suppliers (id, code, name, contact, phone, address, remark)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(id).bind(&code).bind(&name)
            .bind(req.contact.as_deref().unwrap_or("")).bind(req.phone.as_deref().unwrap_or(""))
            .bind(req.address.as_deref().unwrap_or("")).bind(req.remark.as_deref().unwrap_or(""))
            .execute(&mut *tx).await?;
        }
        "customers" => {
            sqlx::query(
                "INSERT INTO customers (id, code, name, contact, phone, address, remark)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(id).bind(&code).bind(&name)
            .bind(req.contact.as_deref().unwrap_or("")).bind(req.phone.as_deref().unwrap_or(""))
            .bind(req.address.as_deref().unwrap_or("")).bind(req.remark.as_deref().unwrap_or(""))
            .execute(&mut *tx).await?;
        }
        "outsource_partners" => {
            sqlx::query(
                "INSERT INTO outsource_partners (id, code, name, contact, phone, address, remark)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(id).bind(&code).bind(&name)
            .bind(req.contact.as_deref().unwrap_or("")).bind(req.phone.as_deref().unwrap_or(""))
            .bind(req.address.as_deref().unwrap_or("")).bind(req.remark.as_deref().unwrap_or(""))
            .execute(&mut *tx).await?;
        }
        "groups" => {
            sqlx::query("INSERT INTO groups (id, code, name) VALUES ($1,$2,$3)")
                .bind(id).bind(&code).bind(&name)
                .execute(&mut *tx).await?;
        }
        _ => unreachable!(),
    }

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "CREATE_MASTERDATA",
        &kind, Some(id.to_string()), None,
        Some(serde_json::json!({ "code": code, "name": name })), None,
    ).await?;

    let out = fetch_json(&mut tx, meta.table, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ---------------------------------------------------------------------------
// 修改（编号变更需保留旧编号；乐观锁校验 version）
// ---------------------------------------------------------------------------

pub async fn update_kind(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((kind, id)): Path<(String, Uuid)>,
    Json(req): Json<UpdateReq>,
) -> AppResult<Json<Value>> {
    require_write(&user)?;
    let meta = kind_meta(&kind)?;
    let mut tx = state.db.begin().await?;

    let current = fetch_json(&mut tx, meta.table, id).await?;
    let old_code = current.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let new_code = req.code.as_ref().map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    if let Some(nc) = &new_code {
        if nc != &old_code {
            if !meta.mutable_code {
                return Err(unprocessable(format!("{}编号创建后不可更改", meta.label)));
            }
            reserve_code(&mut tx, &kind, nc, id).await?;
        }
    }

    let name = req.name.clone();
    let remark = req.remark.clone();

    match kind.as_str() {
        "styles" => {
            let affected = sqlx::query(
                "UPDATE styles SET code=COALESCE($1,code), name=COALESCE($2,name), remark=COALESCE($3,remark),
                 version=version+1, updated_at=now() WHERE id=$4 AND version=$5",
            ).bind(new_code.as_deref()).bind(name.as_deref()).bind(remark.as_deref())
             .bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "colors" => {
            if let Some(n) = &name {
                let key = color_name_key(n);
                if key.is_empty() { return Err(unprocessable("颜色名称不能为空")); }
                sqlx::query("UPDATE colors SET name=$1, name_key=$2, updated_at=now(), version=version+1 WHERE id=$3")
                    .bind(n).bind(&key).bind(id).execute(&mut *tx).await?;
            }
            let affected = sqlx::query(
                "UPDATE colors SET code=COALESCE($1,code), version=version+1, updated_at=now() WHERE id=$2 AND version=$3",
            ).bind(new_code.as_deref()).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "sizes" | "processes" => {
            let sql = format!(
                "UPDATE {} SET code=COALESCE($1,code), name=COALESCE($2,name), sort_order=COALESCE($3,sort_order),
                 version=version+1, updated_at=now() WHERE id=$4 AND version=$5",
                meta.table
            );
            let affected = sqlx::query(&sql)
                .bind(new_code.as_deref()).bind(name.as_deref()).bind(req.sort_order)
                .bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "materials" => {
            let affected = sqlx::query(
                "UPDATE materials SET code=COALESCE($1,code), name=COALESCE($2,name), unit=COALESCE($3,unit),
                 remark=COALESCE($4,remark), version=version+1, updated_at=now() WHERE id=$5 AND version=$6",
            ).bind(new_code.as_deref()).bind(name.as_deref()).bind(req.unit.as_deref()).bind(remark.as_deref())
             .bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "warehouses" => {
            if let Some(true) = req.is_main {
                sqlx::query("UPDATE warehouses SET is_main=FALSE WHERE is_main=TRUE AND id<>$1")
                    .bind(id).execute(&mut *tx).await?;
            }
            let affected = sqlx::query(
                "UPDATE warehouses SET name=COALESCE($1,name), is_main=COALESCE($2,is_main),
                 version=version+1, updated_at=now() WHERE id=$3 AND version=$4",
            ).bind(name.as_deref()).bind(req.is_main).bind(id).bind(req.version)
             .execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "suppliers" | "outsource_partners" => {
            let sql = format!(
                "UPDATE {} SET name=COALESCE($1,name), contact=COALESCE($2,contact), phone=COALESCE($3,phone),
                 address=COALESCE($4,address), remark=COALESCE($5,remark), version=version+1, updated_at=now()
                 WHERE id=$6 AND version=$7",
                meta.table
            );
            let affected = sqlx::query(&sql)
                .bind(name.as_deref()).bind(req.contact.as_deref()).bind(req.phone.as_deref())
                .bind(req.address.as_deref()).bind(remark.as_deref()).bind(id).bind(req.version)
                .execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "customers" => {
            let affected = sqlx::query(
                "UPDATE customers SET code=COALESCE($1,code), name=COALESCE($2,name), contact=COALESCE($3,contact),
                 phone=COALESCE($4,phone), address=COALESCE($5,address), remark=COALESCE($6,remark),
                 version=version+1, updated_at=now() WHERE id=$7 AND version=$8",
            ).bind(new_code.as_deref()).bind(name.as_deref()).bind(req.contact.as_deref())
             .bind(req.phone.as_deref()).bind(req.address.as_deref()).bind(remark.as_deref())
             .bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        "groups" => {
            let affected = sqlx::query(
                "UPDATE groups SET code=COALESCE($1,code), name=COALESCE($2,name),
                 version=version+1, updated_at=now() WHERE id=$3 AND version=$4",
            ).bind(new_code.as_deref()).bind(name.as_deref()).bind(id).bind(req.version)
             .execute(&mut *tx).await?.rows_affected();
            if affected == 0 { return Err(conflict("数据已被他人修改或不存在，请刷新后重试")); }
        }
        _ => unreachable!(),
    }

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "UPDATE_MASTERDATA",
        &kind, Some(id.to_string()), Some(current.clone()),
        Some(serde_json::json!({ "code": new_code, "name": name })), None,
    ).await?;

    let out = fetch_json(&mut tx, meta.table, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ---------------------------------------------------------------------------
// 停用 / 重新启用
// ---------------------------------------------------------------------------

pub async fn set_kind_status(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((kind, id)): Path<(String, Uuid)>,
    Json(req): Json<StatusReq>,
) -> AppResult<Json<Value>> {
    require_write(&user)?;
    let meta = kind_meta(&kind)?;
    let mut tx = state.db.begin().await?;

    let current = fetch_json(&mut tx, meta.table, id).await?;

    if !req.is_active {
        if kind == "warehouses" {
            // 主仓不可停用
            let is_main: bool = sqlx::query_scalar("SELECT is_main FROM warehouses WHERE id=$1")
                .bind(id).fetch_one(&mut *tx).await?;
            if is_main {
                return Err(unprocessable("主仓不可停用"));
            }
            // 有非零结存或有未完成采购收货的仓库不得停用
            let nonzero: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM material_stocks WHERE warehouse_id=$1 AND qty<>0)
             OR EXISTS(SELECT 1 FROM finished_stocks WHERE warehouse_id=$1 AND qty<>0)",
            ).bind(id).fetch_one(&mut *tx).await?;
            if nonzero {
                return Err(conflict("仓库存在非零结存，不能停用"));
            }
            let pending: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM purchase_receipts WHERE warehouse_id=$1 AND status='DRAFT')",
            ).bind(id).fetch_one(&mut *tx).await?;
            if pending {
                return Err(conflict("仓库存在未完成业务，不能停用"));
            }
        }
    }

    let sql = format!(
        "UPDATE {} SET is_active=$1, version=version+1, updated_at=now() WHERE id=$2",
        meta.table
    );
    sqlx::query(&sql).bind(req.is_active).bind(id).execute(&mut *tx).await?;

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "SET_MASTERDATA_STATUS",
        &kind, Some(id.to_string()), Some(current),
        Some(serde_json::json!({ "is_active": req.is_active })), None,
    ).await?;

    let out = fetch_json(&mut tx, meta.table, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ---------------------------------------------------------------------------
// 员工（编号 = 中国大陆手机号）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct EmployeeRow {
    pub id: Uuid,
    pub employee_no: String,
    pub name: String,
    pub group_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub is_active: bool,
    pub remark: String,
    pub version: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct EmployeeCreateReq {
    pub employee_no: String,
    pub name: String,
    pub group_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EmployeeUpdateReq {
    pub employee_no: Option<String>,
    pub name: Option<String>,
    pub group_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub remark: Option<String>,
    pub version: i32,
}

pub async fn list_employees(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Page<EmployeeRow>>> {
    // 数据范围：全厂 / 授权组别
    let scope_groups: Option<Vec<Uuid>> = if user.permissions.production_read_all {
        None
    } else if user.permissions.production_read_group {
        Some(user.groups().to_vec())
    } else {
        return Err(forbidden("无权查看员工资料"));
    };

    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let keyword = q.keyword.map(|k| format!("%{}%", k.trim()));

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM employees
         WHERE ($1::text IS NULL OR employee_no ILIKE $1 OR name ILIKE $1)
           AND ($2::bool IS NULL OR is_active=$2)
           AND ($3::uuid[] IS NULL OR group_id = ANY($3))",
    )
    .bind(keyword.as_deref()).bind(q.is_active).bind(scope_groups.clone())
    .fetch_one(&state.db).await?;

    let items = sqlx::query_as::<_, EmployeeRow>(
        "SELECT id, employee_no, name, group_id, account_id, is_active, remark, version, created_at, updated_at
         FROM employees
         WHERE ($1::text IS NULL OR employee_no ILIKE $1 OR name ILIKE $1)
           AND ($2::bool IS NULL OR is_active=$2)
           AND ($3::uuid[] IS NULL OR group_id = ANY($3))
         ORDER BY created_at DESC, id LIMIT $4 OFFSET $5",
    )
    .bind(keyword.as_deref()).bind(q.is_active).bind(scope_groups.clone())
    .bind(page_size).bind(offset).fetch_all(&state.db).await?;

    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_employee(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<EmployeeCreateReq>,
) -> AppResult<Json<EmployeeRow>> {
    require_write(&user)?;
    let no = req.employee_no.trim().to_string();
    if !is_valid_employee_no(&no) {
        return Err(unprocessable("员工编号必须是以 1 开头的 11 位手机号"));
    }
    if req.name.trim().is_empty() {
        return Err(unprocessable("员工姓名不能为空"));
    }
    let id = Uuid::new_v4();
    let mut tx = state.db.begin().await?;
    reserve_code(&mut tx, "employees", &no, id).await?;

    sqlx::query(
        "INSERT INTO employees (id, employee_no, name, group_id, account_id, remark)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(id).bind(&no).bind(req.name.trim()).bind(req.group_id).bind(req.account_id)
    .bind(req.remark.as_deref().unwrap_or(""))
    .execute(&mut *tx).await?;

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "CREATE_EMPLOYEE",
        "employees", Some(id.to_string()), None,
        Some(serde_json::json!({ "employee_no": no, "name": req.name })), None,
    ).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, EmployeeRow>(
        "SELECT id, employee_no, name, group_id, account_id, is_active, remark, version, created_at, updated_at
         FROM employees WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub async fn update_employee(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<EmployeeUpdateReq>,
) -> AppResult<Json<EmployeeRow>> {
    require_write(&user)?;
    if let Some(no) = &req.employee_no {
        let no = no.trim();
        if !is_valid_employee_no(no) {
            return Err(unprocessable("员工编号必须是以 1 开头的 11 位手机号"));
        }
    }
    let mut tx = state.db.begin().await?;

    let old: Option<String> = sqlx::query_scalar("SELECT employee_no FROM employees WHERE id=$1")
        .bind(id).fetch_optional(&mut *tx).await?;
    let old = old.ok_or_else(|| not_found("员工不存在"))?;

    if let Some(no) = &req.employee_no {
        let no = no.trim();
        if no != old {
            reserve_code(&mut tx, "employees", no, id).await?;
        }
    }

    let affected = sqlx::query(
        "UPDATE employees SET employee_no=COALESCE($1,employee_no), name=COALESCE($2,name),
         group_id=COALESCE($3,group_id), account_id=COALESCE($4,account_id), remark=COALESCE($5,remark),
         version=version+1, updated_at=now() WHERE id=$6 AND version=$7",
    )
    .bind(req.employee_no.as_deref().map(str::trim)).bind(req.name.as_deref())
    .bind(req.group_id).bind(req.account_id).bind(req.remark.as_deref())
    .bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("数据已被他人修改或不存在，请刷新后重试"));
    }
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "UPDATE_EMPLOYEE",
        "employees", Some(id.to_string()), None, None, None,
    ).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, EmployeeRow>(
        "SELECT id, employee_no, name, group_id, account_id, is_active, remark, version, created_at, updated_at
         FROM employees WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub async fn set_employee_status(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<StatusReq>,
) -> AppResult<Json<EmployeeRow>> {
    require_write(&user)?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE employees SET is_active=$1, version=version+1, updated_at=now() WHERE id=$2",
    ).bind(req.is_active).bind(id).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(not_found("员工不存在"));
    }
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "SET_EMPLOYEE_STATUS",
        "employees", Some(id.to_string()), None,
        Some(serde_json::json!({ "is_active": req.is_active })), None,
    ).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, EmployeeRow>(
        "SELECT id, employee_no, name, group_id, account_id, is_active, remark, version, created_at, updated_at
         FROM employees WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/masterdata/:kind", get(list_kind).post(create_kind))
        .route("/masterdata/:kind/:id", axum::routing::patch(update_kind))
        .route("/masterdata/:kind/:id/status", post(set_kind_status))
        .route("/employees", get(list_employees).post(create_employee))
        .route("/employees/:id", axum::routing::patch(update_employee))
        .route("/employees/:id/status", post(set_employee_status))
}
