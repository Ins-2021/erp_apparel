# 服装生产企业 ERP 系统

面向服装制造企业内部的生产管理系统，覆盖 **账号权限、基础资料、生产单与规格矩阵、裁床登记、报工/审核/返工、计件工资结算、材料库存/采购、外协加工、成品库存/入库、销售/配货/发货、退货换货、财务、通用控制** 等 13 个业务领域。

技术栈：**Rust（Axum + SQLx） + Vue 3（Element Plus） + PostgreSQL 16 + Redis 7**，一键 `docker-compose` 部署。

---

## 一、架构总览

```
浏览器（PC 管理端 / 工人移动端 PWA）
        │  HTTP(S)  /api
        ▼
┌────────────────────┐        ┌──────────────┐
│  frontend (nginx)  │  ───▶  │ backend:8080 │  Rust / Axum
│  Vue3 + ElementPlus │ 反代    │  JWT + RBAC  │
└────────────────────┘        └──────┬───────┘
                                     │
                        ┌────────────┴────────────┐
                        ▼                         ▼
                 ┌─────────────┐           ┌─────────────┐
                 │ PostgreSQL16│           │   Redis 7   │
                 │  业务数据    │           │ 会话 / 令牌  │
                 └─────────────┘           └─────────────┘
```

| 组件 | 目录 | 说明 |
| --- | --- | --- |
| 后端 | [`backend/`](backend/) | Rust + Axum + SQLx，REST API，JWT 会话存 Redis |
| 前端 | [`frontend/`](frontend/) | Vue3 + TypeScript + Element Plus，Hash 路由，含工人移动端 |
| 编排 | [`docker-compose.yml`](docker-compose.yml) | postgres / redis / backend / frontend 四服务 |

---

## 二、快速开始（docker-compose）

```bash
# 1. 准备环境变量
cp .env.example .env
#   按需修改 .env（尤其 JWT_SECRET 与 ADMIN_PASSWORD）

# 2. 构建并启动全部服务
docker compose up -d --build

# 3. 查看状态（等待 healthcheck 通过）
docker compose ps
docker compose logs -f backend
```

启动完成后访问：**http://localhost:8088**（端口由 `.env` 中 `WEB_PORT` 控制）。

默认管理员账号：`admin / admin12345`，**首次登录会强制修改密码**。

> 后端启动时自动执行数据库迁移，并在无账号时创建初始管理员。

### 常用命令

```bash
docker compose up -d --build     # 重新构建并启动
docker compose logs -f backend   # 跟踪后端日志
docker compose down              # 停止（保留数据卷）
docker compose down -v           # 停止并清空数据（谨慎）
```

---

## 三、本地开发

### 依赖

- Rust 1.80+
- Node.js 20+
- PostgreSQL 16、Redis 7

### 后端

```bash
cd backend
export DATABASE_URL="postgres://erp:erp_password@localhost:5432/apparel_erp"
export REDIS_URL="redis://localhost:6379"
export JWT_SECRET="dev-secret-change-me"
cargo run
# 监听 0.0.0.0:8080，自动迁移 + 初始化管理员
```

### 前端

```bash
cd frontend
npm install
npm run dev      # 开发服务器 0.0.0.0:5173，已配置 /api 代理 → localhost:8080
npm run build    # 类型检查 + 生产构建，产物在 dist/
```

---

## 四、后端环境变量

| 变量 | 默认值 | 说明 |
| --- | --- | --- |
| `DATABASE_URL` | `postgres://erp:erp_password@localhost:5432/apparel_erp` | PostgreSQL 连接串 |
| `REDIS_URL` | `redis://localhost:6379` | Redis 连接串 |
| `APP_ENV` | `development` | 运行环境；设为 `production` 时启动强制校验安全项 |
| `JWT_SECRET` | `dev-secret-change-me` | JWT 签名密钥（生产必改） |
| `JWT_TTL_MINUTES` | `720` | 会话有效期（分钟） |
| `APP_BIND_ADDR` | `0.0.0.0:8080` | 监听地址 |
| `CORS_ORIGINS` | `*` | 允许跨域来源，逗号分隔（生产禁止 `*`） |
| `DB_MAX_CONNECTIONS` | `10` | 连接池上限 |
| `ADMIN_USERNAME` | `admin` | 初始管理员用户名 |
| `ADMIN_PASSWORD` | `admin12345` | 初始管理员密码（生产必改） |
| `RUST_LOG` | `info,sqlx=warn` | 日志级别 |

---

## 五、核心设计

### 权限与数据范围

- **5 个固定角色**：`ADMIN` / `PROD_MANAGER` / `TEAM_LEADER` / `WORKER` / `FINANCE`
- **21 项布尔权限**，注册于 [`permissions.rs`](backend/src/permissions.rs)
- **数据范围**：`view_all_data`（全部）/ `view_group_data`（本组）/ `view_self_report`（本人）
- 每次读写都经过 [认证中间件](backend/src/auth/middleware.rs) 校验 JWT + Redis 会话，并注入 `employee_id` / `group_ids`

### 一致性与并发

- 乐观锁：业务单据带 `version` 字段，更新时校验
- 行锁：`SELECT ... FOR UPDATE` 处理库存、工资等热点
- 咨询锁：`pg_advisory_xact_lock(8801)` 保护「最后一个管理员」等关键不变量
- 幂等：报工等接口使用幂等键，部分唯一索引 `(created_by, idempotency_key)`

### 库存与金额

- 库存**仅由已过账单据 + 库存流水**形成，不可直接改数
- 已过账 / 已锁定单据不可覆盖（状态机控制）
- 金额统一使用 **十进制**（`rust_decimal`），避免浮点误差

### 单号与时间

- 单号生成：[`docno.rs`](backend/src/docno.rs) 基于 `doc_sequences(prefix, period, last_no)` 自增
- 时间统一 **北京时间（UTC+8）**；工资结算按自然月

### 审计

- 关键写操作与业务写在**同一事务**内记录到 `audit_logs`（[`audit.rs`](backend/src/audit.rs)）

---

## 六、业务模块与路由

后端 API 统一前缀 `/api`，路由装配见 [`modules/mod.rs`](backend/src/modules/mod.rs)。

| 模块 | 源文件 | 主要路由 |
| --- | --- | --- |
| 认证 | `auth/` | `/api/auth/login`、`/me`、`/change-password`、`/logout` |
| 账号角色 | [`account.rs`](backend/src/modules/account.rs) | `/api/roles`、`/api/accounts` |
| 基础资料 | [`masterdata.rs`](backend/src/modules/masterdata.rs) | `/api/master/:kind`（组/款号/颜色/尺码/工序/物料/仓库/供应商/客户/外协厂/员工） |
| 生产单 | [`production.rs`](backend/src/modules/production.rs) | `/api/production-orders`（含规格矩阵、确认/关闭/取消、报工码） |
| 裁床 | [`cutting.rs`](backend/src/modules/cutting.rs) | `/api/cutting-tasks` |
| 报工 | [`reporting.rs`](backend/src/modules/reporting.rs) | `/api/work-reports`、`/rework-tasks`、审核 |
| 工资 | [`wages.rs`](backend/src/modules/wages.rs) | `/api/piece-rates`、`/api/wage-settlements`、生成/锁定/补差 |
| 材料库存 | [`inventory.rs`](backend/src/modules/inventory.rs) | `/api/material-stocks`、`/material-txns`、`/material-transfers` |
| 采购 | [`purchase.rs`](backend/src/modules/purchase.rs) | `/api/purchase-orders`、`/purchase-receipts`、`/purchase-reversals` |
| 外协 | [`outsource.rs`](backend/src/modules/outsource.rs) | `/api/outsource-orders` |
| 成品库存 | [`finished.rs`](backend/src/modules/finished.rs) | `/api/finished-stocks`、`/finished-inbounds` |
| 销售 | [`sales.rs`](backend/src/modules/sales.rs) | `/api/sales-orders`、`/allocations`、`/shipments`、`/fulfillment-board` |
| 退货换货 | [`returns.rs`](backend/src/modules/returns.rs) | `/api/sales-returns`、`/sales-exchanges` |
| 财务 | [`finance.rs`](backend/src/modules/finance.rs) | `/api/receivables`、`/payables`、`/receipts-payments`、`/expenses`、`/finance/summary` |

---

## 七、前端功能

- **PC 管理端**：生产 / 工资 / 仓储 / 采购 / 销售 / 财务 / 系统 七大分组，见 [`nav.ts`](frontend/src/nav.ts)
- **工人移动端 PWA**：[`worker/WorkerReport.vue`](frontend/src/views/worker/WorkerReport.vue)，扫码/输入报工码 → 增减数量 → 幂等提交 → 查看我的报工
- **通用基础资料页**：11 类基础资料的标签页式 CRUD，见 [`masterdata/`](frontend/src/views/masterdata/)
- 路由守卫：未登录跳登录；需改密跳改密页；工人跳工人端；按 `meta.perm` 做权限校验

---

## 八、目录结构

```
.
├── backend/
│   ├── src/
│   │   ├── auth/               # JWT / 会话 / 密码 / 认证中间件
│   │   ├── modules/            # 13 个业务模块
│   │   ├── main.rs             # 入口：迁移 + 装配路由
│   │   ├── config.rs           # 环境变量
│   │   ├── db.rs               # PG / Redis 连接
│   │   ├── permissions.rs      # 权限与数据范围
│   │   ├── docno.rs            # 单号生成
│   │   ├── audit.rs            # 审计
│   │   └── timeutil.rs         # 北京时间 / 自然月
│   ├── migrations/0001_init.sql
│   ├── Cargo.toml
│   └── Dockerfile
├── frontend/
│   ├── src/
│   │   ├── api/                # axios 封装 + 各模块 API
│   │   ├── stores/             # Pinia
│   │   ├── router/             # 路由与守卫
│   │   ├── layouts/            # MainLayout
│   │   ├── views/              # 各业务视图
│   │   └── nav.ts              # 菜单
│   ├── nginx.conf
│   └── Dockerfile
├── docker-compose.yml
├── .env.example
└── README.md
```

---

## 九、注意事项

- 生产环境请务必修改 `JWT_SECRET` 与 `ADMIN_PASSWORD`，并将 `CORS_ORIGINS` 设为具体来源；设置 `APP_ENV=production` 后，若仍使用默认密钥/密码或 `CORS_ORIGINS=*`，后端将在启动时直接拒绝启动（开发环境仅打印告警）。
- 数据持久化在 Docker 卷 `pg_data`、`redis_data`；`docker compose down -v` 会清空。
- 金额字段在 JSON 中以字符串返回（`rust_decimal` 十进制精确表示）。
