use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::audit;
use crate::auth::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::pagination::{Page, PageQuery};
use crate::state::AppState;

type FieldDef = (&'static str, &'static str);

struct KindSpec {
    table: &'static str,
    fields: &'static [FieldDef],
    required: &'static [&'static str],
    search: &'static [&'static str],
    label: &'static str,
    order: &'static str,
}

fn spec(kind: &str) -> Option<KindSpec> {
    let s = match kind {
        "groups" => KindSpec {
            table: "groups",
            fields: &[("code", "text"), ("name", "text"), ("is_active", "boolean"), ("remark", "text")],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "组",
            order: "t.created_at DESC",
        },
        "styles" => KindSpec {
            table: "styles",
            fields: &[
                ("style_no", "text"),
                ("name", "text"),
                ("category", "text"),
                ("season", "text"),
                ("is_active", "boolean"),
                ("remark", "text"),
            ],
            required: &["style_no", "name"],
            search: &["style_no", "name"],
            label: "款号",
            order: "t.created_at DESC",
        },
        "colors" => KindSpec {
            table: "colors",
            fields: &[("code", "text"), ("name", "text"), ("is_active", "boolean")],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "颜色",
            order: "t.created_at DESC",
        },
        "sizes" => KindSpec {
            table: "sizes",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("sort_order", "integer"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "尺码",
            order: "t.sort_order ASC, t.created_at ASC",
        },
        "processes" => KindSpec {
            table: "processes",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("default_rate", "numeric"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "工序",
            order: "t.created_at DESC",
        },
        "materials" => KindSpec {
            table: "materials",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("spec", "text"),
                ("unit", "text"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "物料",
            order: "t.created_at DESC",
        },
        "warehouses" => KindSpec {
            table: "warehouses",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("kind", "text"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "仓库",
            order: "t.created_at DESC",
        },
        "suppliers" => KindSpec {
            table: "suppliers",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("contact", "text"),
                ("phone", "text"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "供应商",
            order: "t.created_at DESC",
        },
        "customers" => KindSpec {
            table: "customers",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("contact", "text"),
                ("phone", "text"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "客户",
            order: "t.created_at DESC",
        },
        "outsource-factories" => KindSpec {
            table: "outsource_factories",
            fields: &[
                ("code", "text"),
                ("name", "text"),
                ("contact", "text"),
                ("phone", "text"),
                ("is_active", "boolean"),
            ],
            required: &["code", "name"],
            search: &["code", "name"],
            label: "外协加工方",
            order: "t.created_at DESC",
        },
        "employees" => KindSpec {
            table: "employees",
            fields: &[
                ("employee_no", "text"),
                ("name", "text"),
                ("group_id", "uuid"),
                ("account_id", "uuid"),
                ("is_active", "boolean"),
                ("remark", "text"),
            ],
            required: &["employee_no", "name"],
            search: &["employee_no", "name"],
            label: "员工",
            order: "t.created_at DESC",
        },
        _ => return None,
    };
    Some(s)
}

fn value_to_string(v: &Value, field: &str) -> AppResult<Option<String>> {
    Ok(match v {
        Value::Null => None,
        Value::Bool(b) => Some(if *b { "true".into() } else { "false".into() }),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        _ => return Err(AppError::BadRequest(format!("字段 {field} 取值类型不支持"))),
    })
}

fn validate_employee(field: &str, val: Option<&str>) -> AppResult<()> {
    if field == "employee_no" {
        if let Some(v) = val {
            let is_phone = v.len() == 11 && v.starts_with('1') && v.chars().all(|c| c.is_ascii_digit());
            if !is_phone {
                return Err(AppError::BadRequest("员工工号须为 11 位手机号".into()));
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct MdQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    include_inactive: Option<bool>,
}

impl MdQuery {
    fn page_query(&self) -> PageQuery {
        PageQuery {
            page: self.page,
            page_size: self.page_size,
            keyword: self.keyword.clone(),
        }
    }
}

pub async fn list(
    State(state): State<AppState>,
    _user: CurrentUser,
    Path(kind): Path<String>,
    Query(q): Query<MdQuery>,
) -> AppResult<Json<Page<Value>>> {
    let sp = spec(&kind).ok_or_else(|| AppError::NotFound("未知资料类型".into()))?;
    let pq = q.page_query();

    let mut where_sql = String::from("WHERE 1=1");
    let mut params: Vec<String> = Vec::new();
    if q.include_inactive != Some(true) {
        where_sql.push_str(" AND t.is_active = TRUE");
    }
    if let Some(kw) = pq.keyword_like() {
        params.push(kw);
        let idx = params.len();
        let cond = sp
            .search
            .iter()
            .map(|c| format!("t.{c} ILIKE ${idx}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        where_sql.push_str(&format!(" AND ({cond})"));
    }

    let count_sql = format!("SELECT count(*) FROM {} t {}", sp.table, where_sql);
    let mut cq = sqlx::query_scalar::<_, i64>(&count_sql);
    for p in &params {
        cq = cq.bind(p);
    }
    let total: i64 = cq.fetch_one(&state.db).await?;

    let sql = format!(
        "SELECT to_jsonb(t) AS data FROM {} t {} ORDER BY {} LIMIT ${} OFFSET ${}",
        sp.table,
        where_sql,
        sp.order,
        params.len() + 1,
        params.len() + 2
    );
    let mut query = sqlx::query(&sql);
    for p in &params {
        query = query.bind(p);
    }
    query = query.bind(pq.page_size()).bind((pq.page() - 1) * pq.page_size());
    let rows = query.fetch_all(&state.db).await?;
    let items: Vec<Value> = rows.iter().map(|r| {
        use sqlx::Row;
        r.get::<Value, _>("data")
    }).collect();

    Ok(Json(Page::new(items, total, &pq)))
}

pub async fn get_one(
    State(state): State<AppState>,
    _user: CurrentUser,
    Path((kind, id)): Path<(String, Uuid)>,
) -> AppResult<Json<Value>> {
    let sp = spec(&kind).ok_or_else(|| AppError::NotFound("未知资料类型".into()))?;
    let sql = format!("SELECT to_jsonb(t) AS data FROM {} t WHERE t.id = $1", sp.table);
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let row = row.ok_or_else(|| AppError::NotFound(format!("{}不存在", sp.label)))?;
    use sqlx::Row;
    Ok(Json(row.get::<Value, _>("data")))
}

pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(kind): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let sp = spec(&kind).ok_or_else(|| AppError::NotFound("未知资料类型".into()))?;
    user.permissions.require(user.permissions.manage_masterdata, "维护基础资料")?;
    let obj = body
        .as_object()
        .ok_or_else(|| AppError::BadRequest("请求体须为 JSON 对象".into()))?
        .clone();

    for req in sp.required {
        let present = obj
            .get(*req)
            .map(|v| !v.is_null())
            .unwrap_or(false);
        if !present {
            return Err(AppError::BadRequest(format!("缺少必填字段：{req}")));
        }
    }

    let mut cols: Vec<String> = Vec::new();
    let mut phs: Vec<String> = Vec::new();
    let mut binds: Vec<Option<String>> = Vec::new();

    for (name, cast) in sp.fields {
        let has = obj.contains_key(*name);
        // is_active 缺省为 true
        let raw = if !has && *name == "is_active" {
            Some(Value::Bool(true))
        } else if has {
            Some(obj.get(*name).cloned().unwrap())
        } else {
            None
        };
        if let Some(v) = raw {
            let s = value_to_string(&v, name)?;
            validate_employee(name, s.as_deref())?;
            cols.push(name.to_string());
            binds.push(s);
            phs.push(format!("${}::{}", binds.len(), cast));
        }
    }

    let insert_sql = format!(
        "INSERT INTO {} ({}) VALUES ({}) RETURNING id",
        sp.table,
        cols.join(", "),
        phs.join(", ")
    );

    let mut tx = state.db.begin().await?;
    let mut query = sqlx::query_scalar::<_, Uuid>(&insert_sql);
    for b in &binds {
        query = query.bind(b);
    }
    let new_id = query.fetch_one(&mut *tx).await?;

    let row = sqlx::query(&format!(
        "SELECT to_jsonb(t) AS data FROM {} t WHERE t.id = $1",
        sp.table
    ))
    .bind(new_id)
    .fetch_one(&mut *tx)
    .await?;
    use sqlx::Row;
    let data = row.get::<Value, _>("data");

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        &kind,
        Some(&new_id.to_string()),
        json!({ "data": data }),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(data))
}

pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((kind, id)): Path<(String, Uuid)>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let sp = spec(&kind).ok_or_else(|| AppError::NotFound("未知资料类型".into()))?;
    user.permissions.require(user.permissions.manage_masterdata, "维护基础资料")?;
    let obj = body
        .as_object()
        .ok_or_else(|| AppError::BadRequest("请求体须为 JSON 对象".into()))?
        .clone();

    let mut sets: Vec<String> = Vec::new();
    let mut binds: Vec<Option<String>> = Vec::new();
    for (name, cast) in sp.fields {
        if let Some(v) = obj.get(*name) {
            let s = value_to_string(v, name)?;
            validate_employee(name, s.as_deref())?;
            binds.push(s);
            sets.push(format!("{name} = ${}::{}", binds.len(), cast));
        }
    }
    if sets.is_empty() {
        return Err(AppError::BadRequest("没有需要更新的字段".into()));
    }

    let id_pos = binds.len() + 1;
    let sql = format!(
        "UPDATE {} SET {} WHERE id = ${}::uuid",
        sp.table,
        sets.join(", "),
        id_pos
    );

    let mut tx = state.db.begin().await?;
    let mut query = sqlx::query(&sql);
    for b in &binds {
        query = query.bind(b);
    }
    let affected = query.bind(id).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(AppError::NotFound("记录不存在".into()));
    }
    let row = sqlx::query(&format!(
        "SELECT to_jsonb(t) AS data FROM {} t WHERE t.id = $1",
        sp.table
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    use sqlx::Row;
    let data = row.get::<Value, _>("data");
    audit::record(
        &mut tx,
        Some(user.account_id),
        "UPDATE",
        &kind,
        Some(&id.to_string()),
        json!({ "data": data }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(data))
}

/// 启用/停用
pub async fn toggle(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((kind, id)): Path<(String, Uuid)>,
) -> AppResult<Json<Value>> {
    let sp = spec(&kind).ok_or_else(|| AppError::NotFound("未知资料类型".into()))?;
    user.permissions.require(user.permissions.manage_masterdata, "维护基础资料")?;

    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(&format!(
        "UPDATE {} SET is_active = NOT is_active WHERE id = $1::uuid",
        sp.table
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::NotFound("记录不存在".into()));
    }
    let row = sqlx::query(&format!(
        "SELECT to_jsonb(t) AS data FROM {} t WHERE t.id = $1",
        sp.table
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    use sqlx::Row;
    let data = row.get::<Value, _>("data");
    audit::record(
        &mut tx,
        Some(user.account_id),
        "TOGGLE_ACTIVE",
        &kind,
        Some(&id.to_string()),
        json!({ "is_active": data.get("is_active") }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/master/:kind", get(list).post(create))
        .route("/master/:kind/:id", get(get_one).patch(update))
        .route("/master/:kind/:id/toggle", post(toggle))
        .route("/master/:kind/:id/activate", patch(toggle))
}
