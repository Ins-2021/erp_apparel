-- 服装 ERP 初始化架构
-- 所有主键使用 UUID；金额统一 NUMERIC(16,4)；时间使用 TIMESTAMPTZ（北京时间在应用层处理）

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- ============ 角色 / 账号 / 审计 ============
CREATE TABLE roles (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL
);
INSERT INTO roles (code, name) VALUES
    ('ADMIN', '系统管理员'),
    ('PROD_MANAGER', '生产主管'),
    ('TEAM_LEADER', '组长'),
    ('WORKER', '工人'),
    ('FINANCE', '财务');

CREATE TABLE accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    display_name TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    must_change_password BOOLEAN NOT NULL DEFAULT FALSE,
    version INTEGER NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE account_roles (
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    role_code TEXT NOT NULL REFERENCES roles(code),
    PRIMARY KEY (account_id, role_code)
);

CREATE TABLE audit_logs (
    id BIGSERIAL PRIMARY KEY,
    account_id UUID,
    action TEXT NOT NULL,
    entity TEXT NOT NULL,
    entity_id TEXT,
    detail JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_audit_entity ON audit_logs(entity, entity_id);
CREATE INDEX idx_audit_created ON audit_logs(created_at DESC);

-- ============ 基础资料 ============
CREATE TABLE groups (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    remark TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE styles (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    style_no TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    category TEXT,
    season TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    remark TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE colors (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE sizes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE processes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    default_rate NUMERIC(14,4) NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE materials (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    spec TEXT,
    unit TEXT NOT NULL DEFAULT '米',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE warehouses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'MATERIAL', -- MATERIAL / FINISHED / MIXED
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE suppliers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    contact TEXT,
    phone TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE customers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    contact TEXT,
    phone TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE outsource_factories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    contact TEXT,
    phone TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE employees (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    employee_no TEXT NOT NULL UNIQUE, -- 11 位手机号
    name TEXT NOT NULL,
    group_id UUID REFERENCES groups(id),
    account_id UUID REFERENCES accounts(id),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    remark TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_employee_group ON employees(group_id);

-- 组与组长关系（数据范围用）
CREATE TABLE group_leaders (
    group_id UUID NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, employee_id)
);

-- ============ 生产单 ============
CREATE TABLE production_orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no TEXT NOT NULL UNIQUE,
    style_id UUID NOT NULL REFERENCES styles(id),
    customer_id UUID REFERENCES customers(id),
    plan_qty INTEGER NOT NULL DEFAULT 0,
    plan_start_date DATE,
    plan_end_date DATE,
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/CONFIRMED/CLOSED/CANCELLED
    remark TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE production_order_specs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    production_order_id UUID NOT NULL REFERENCES production_orders(id) ON DELETE CASCADE,
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    plan_qty INTEGER NOT NULL DEFAULT 0,
    UNIQUE (production_order_id, color_id, size_id)
);

CREATE TABLE production_order_groups (
    production_order_id UUID NOT NULL REFERENCES production_orders(id) ON DELETE CASCADE,
    group_id UUID NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    PRIMARY KEY (production_order_id, group_id)
);

CREATE TABLE production_order_employees (
    production_order_id UUID NOT NULL REFERENCES production_orders(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    PRIMARY KEY (production_order_id, employee_id)
);

-- 裁床登记
CREATE TABLE cutting_tasks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    task_no TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    cut_qty INTEGER NOT NULL,
    cutter TEXT,
    cut_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    status TEXT NOT NULL DEFAULT 'POSTED', -- POSTED/CANCELLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 报工码（工人扫码报工）
CREATE TABLE report_codes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    process_id UUID NOT NULL REFERENCES processes(id),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============ 报工 / 审核 / 返工 ============
CREATE TABLE work_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_no TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    process_id UUID NOT NULL REFERENCES processes(id),
    employee_id UUID NOT NULL REFERENCES employees(id),
    qty INTEGER NOT NULL,
    qty_ok INTEGER NOT NULL DEFAULT 0,
    qty_rework INTEGER NOT NULL DEFAULT 0,
    qty_scrap INTEGER NOT NULL DEFAULT 0,
    rate_amount NUMERIC(14,4) NOT NULL DEFAULT 0,
    wage_state TEXT NOT NULL DEFAULT 'PENDING', -- PENDING/REVIEWED/SETTLED
    status TEXT NOT NULL DEFAULT 'PENDING', -- PENDING/REVIEWED
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    remark TEXT,
    idempotency_key TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    reviewed_by UUID,
    reviewed_at TIMESTAMPTZ,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX uq_work_report_idem ON work_reports(created_by, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
CREATE INDEX idx_work_report_emp ON work_reports(employee_id, occurred_at);
CREATE INDEX idx_work_report_order ON work_reports(production_order_id);

CREATE TABLE rework_tasks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    task_no TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    source_report_id UUID REFERENCES work_reports(id),
    process_id UUID NOT NULL REFERENCES processes(id),
    qty INTEGER NOT NULL,
    ok_qty INTEGER NOT NULL DEFAULT 0,
    scrap_qty INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'PENDING', -- PENDING/DONE
    remark TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at TIMESTAMPTZ
);

-- ============ 计件单价 / 工资 ============
CREATE TABLE piece_rates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    process_id UUID NOT NULL REFERENCES processes(id),
    employee_id UUID REFERENCES employees(id), -- NULL 表示通用单价
    rate_amount NUMERIC(14,4) NOT NULL,
    effective_from TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_piece_rate_lookup ON piece_rates(process_id, effective_from DESC);

CREATE TABLE wage_settlements (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_no TEXT NOT NULL UNIQUE,
    month TEXT NOT NULL UNIQUE, -- YYYY-MM
    status TEXT NOT NULL DEFAULT 'PENDING_REVIEW', -- PENDING_REVIEW/LOCKED
    total_amount NUMERIC(16,4) NOT NULL DEFAULT 0,
    item_count INTEGER NOT NULL DEFAULT 0,
    generated_by UUID,
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    locked_at TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE wage_settlement_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_id UUID NOT NULL REFERENCES wage_settlements(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id),
    process_id UUID NOT NULL REFERENCES processes(id),
    ok_qty INTEGER NOT NULL DEFAULT 0,
    rate_amount NUMERIC(14,4) NOT NULL DEFAULT 0,
    amount NUMERIC(16,4) NOT NULL DEFAULT 0
);

CREATE TABLE wage_supplements (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_id UUID NOT NULL REFERENCES wage_settlements(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id),
    amount NUMERIC(16,4) NOT NULL,
    reason TEXT NOT NULL,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============ 库存 ============
CREATE TABLE material_stocks (
    material_id UUID NOT NULL REFERENCES materials(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    qty NUMERIC(16,4) NOT NULL DEFAULT 0,
    version INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (material_id, warehouse_id)
);

CREATE TABLE material_txns (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    txn_no TEXT NOT NULL,
    material_id UUID NOT NULL REFERENCES materials(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    direction TEXT NOT NULL, -- IN / OUT
    qty NUMERIC(16,4) NOT NULL,
    source_type TEXT NOT NULL,
    source_id UUID,
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_material_txn_mat ON material_txns(material_id, warehouse_id);

CREATE TABLE material_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_no TEXT NOT NULL UNIQUE,
    from_warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    to_warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/POSTED/CANCELLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_at TIMESTAMPTZ
);

CREATE TABLE material_transfer_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_id UUID NOT NULL REFERENCES material_transfers(id) ON DELETE CASCADE,
    material_id UUID NOT NULL REFERENCES materials(id),
    qty NUMERIC(16,4) NOT NULL
);

-- 成品库存（款号×颜色×尺码×仓库）
CREATE TABLE finished_stocks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    style_id UUID NOT NULL REFERENCES styles(id),
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    qty NUMERIC(16,4) NOT NULL DEFAULT 0,
    version INTEGER NOT NULL DEFAULT 1,
    UNIQUE (style_id, color_id, size_id, warehouse_id)
);

CREATE TABLE finished_txns (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    txn_no TEXT NOT NULL,
    style_id UUID NOT NULL REFERENCES styles(id),
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    direction TEXT NOT NULL, -- IN / OUT
    qty NUMERIC(16,4) NOT NULL,
    source_type TEXT NOT NULL,
    source_id UUID,
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============ 采购 ============
CREATE TABLE purchase_orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no TEXT NOT NULL UNIQUE,
    supplier_id UUID NOT NULL REFERENCES suppliers(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/CONFIRMED/CLOSED/CANCELLED
    remark TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE purchase_order_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    purchase_order_id UUID NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
    material_id UUID NOT NULL REFERENCES materials(id),
    order_qty NUMERIC(16,4) NOT NULL,
    unit_price NUMERIC(14,4) NOT NULL DEFAULT 0,
    received_qty NUMERIC(16,4) NOT NULL DEFAULT 0
);

CREATE TABLE purchase_receipts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_no TEXT NOT NULL UNIQUE,
    purchase_order_id UUID NOT NULL REFERENCES purchase_orders(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/POSTED/CANCELLED
    remark TEXT,
    idempotency_key TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX uq_receipt_idem ON purchase_receipts(created_by, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE TABLE purchase_receipt_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_id UUID NOT NULL REFERENCES purchase_receipts(id) ON DELETE CASCADE,
    purchase_order_line_id UUID NOT NULL REFERENCES purchase_order_lines(id),
    qty NUMERIC(16,4) NOT NULL
);

CREATE TABLE purchase_reversals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    reversal_no TEXT NOT NULL UNIQUE,
    receipt_id UUID NOT NULL REFERENCES purchase_receipts(id),
    receipt_line_id UUID NOT NULL REFERENCES purchase_receipt_lines(id),
    qty NUMERIC(16,4) NOT NULL,
    reason TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============ 外协加工 ============
CREATE TABLE outsource_orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no TEXT NOT NULL UNIQUE,
    factory_id UUID NOT NULL REFERENCES outsource_factories(id),
    production_order_id UUID REFERENCES production_orders(id),
    process_id UUID REFERENCES processes(id),
    qty INTEGER NOT NULL DEFAULT 0,
    unit_price NUMERIC(14,4) NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/SENT/RECEIVED/CLOSED/CANCELLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============ 成品入库 ============
CREATE TABLE finished_inbounds (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    inbound_no TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/POSTED/CANCELLED
    remark TEXT,
    idempotency_key TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX uq_inbound_idem ON finished_inbounds(created_by, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE TABLE finished_inbound_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    inbound_id UUID NOT NULL REFERENCES finished_inbounds(id) ON DELETE CASCADE,
    production_order_spec_id UUID NOT NULL REFERENCES production_order_specs(id),
    qty NUMERIC(16,4) NOT NULL,
    over_plan_reason TEXT
);

-- ============ 销售 / 配货 / 发货 ============
CREATE TABLE sales_orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no TEXT NOT NULL UNIQUE,
    customer_id UUID NOT NULL REFERENCES customers(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/CONFIRMED/CLOSED/CANCELLED
    remark TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE sales_order_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sales_order_id UUID NOT NULL REFERENCES sales_orders(id) ON DELETE CASCADE,
    style_id UUID NOT NULL REFERENCES styles(id),
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    demand_qty NUMERIC(16,4) NOT NULL,
    unit_price NUMERIC(14,4) NOT NULL DEFAULT 0,
    shipped_qty NUMERIC(16,4) NOT NULL DEFAULT 0
);

CREATE TABLE allocations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_no TEXT NOT NULL UNIQUE,
    sales_order_id UUID NOT NULL REFERENCES sales_orders(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/CONFIRMED/CANCELLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    confirmed_at TIMESTAMPTZ
);

CREATE TABLE allocation_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_id UUID NOT NULL REFERENCES allocations(id) ON DELETE CASCADE,
    sales_order_line_id UUID NOT NULL REFERENCES sales_order_lines(id),
    allocated_qty NUMERIC(16,4) NOT NULL
);

CREATE TABLE shipments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    shipment_no TEXT NOT NULL UNIQUE,
    allocation_id UUID NOT NULL REFERENCES allocations(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/POSTED/CANCELLED
    remark TEXT,
    idempotency_key TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX uq_shipment_idem ON shipments(created_by, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE TABLE shipment_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    shipment_id UUID NOT NULL REFERENCES shipments(id) ON DELETE CASCADE,
    allocation_line_id UUID NOT NULL REFERENCES allocation_lines(id),
    actual_style_id UUID NOT NULL REFERENCES styles(id),
    actual_color_id UUID NOT NULL REFERENCES colors(id),
    actual_size_id UUID NOT NULL REFERENCES sizes(id),
    actual_qty NUMERIC(16,4) NOT NULL,
    unit_price NUMERIC(14,4) NOT NULL DEFAULT 0,
    is_substitution BOOLEAN NOT NULL DEFAULT FALSE,
    substitution_reason TEXT,
    customer_confirmed BOOLEAN NOT NULL DEFAULT FALSE
);

-- ============ 销售退货 / 换货 ============
CREATE TABLE sales_returns (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_no TEXT NOT NULL UNIQUE,
    sales_order_id UUID REFERENCES sales_orders(id),
    customer_id UUID NOT NULL REFERENCES customers(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    kind TEXT NOT NULL DEFAULT 'RETURN', -- RETURN / EXCHANGE
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/POSTED/CANCELLED
    remark TEXT,
    idempotency_key TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX uq_return_idem ON sales_returns(created_by, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE TABLE sales_return_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_id UUID NOT NULL REFERENCES sales_returns(id) ON DELETE CASCADE,
    style_id UUID NOT NULL REFERENCES styles(id),
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    qty NUMERIC(16,4) NOT NULL,
    unit_price NUMERIC(14,4) NOT NULL DEFAULT 0,
    disposition TEXT NOT NULL DEFAULT 'RESTOCK' -- RESTOCK / SCRAP
);

CREATE TABLE exchanges (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    exchange_no TEXT NOT NULL UNIQUE,
    sales_return_id UUID NOT NULL REFERENCES sales_returns(id),
    customer_id UUID NOT NULL REFERENCES customers(id),
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT/POSTED/CANCELLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_at TIMESTAMPTZ
);

CREATE TABLE exchange_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    exchange_id UUID NOT NULL REFERENCES exchanges(id) ON DELETE CASCADE,
    style_id UUID NOT NULL REFERENCES styles(id),
    color_id UUID NOT NULL REFERENCES colors(id),
    size_id UUID NOT NULL REFERENCES sizes(id),
    qty NUMERIC(16,4) NOT NULL,
    unit_price NUMERIC(14,4) NOT NULL DEFAULT 0
);

-- ============ 财务 ============
CREATE TABLE receivables (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    doc_no TEXT NOT NULL UNIQUE,
    customer_id UUID NOT NULL REFERENCES customers(id),
    source_type TEXT NOT NULL,
    source_id UUID,
    amount NUMERIC(16,4) NOT NULL,
    settled_amount NUMERIC(16,4) NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'OPEN', -- OPEN/PARTIAL/SETTLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE payables (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    doc_no TEXT NOT NULL UNIQUE,
    supplier_id UUID NOT NULL REFERENCES suppliers(id),
    source_type TEXT NOT NULL,
    source_id UUID,
    amount NUMERIC(16,4) NOT NULL,
    settled_amount NUMERIC(16,4) NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'OPEN', -- OPEN/PARTIAL/SETTLED
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE receipts_payments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    pv_no TEXT NOT NULL UNIQUE,
    direction TEXT NOT NULL, -- RECEIPT(收款) / PAYMENT(付款)
    party_type TEXT NOT NULL, -- CUSTOMER / SUPPLIER
    party_id UUID NOT NULL,
    amount NUMERIC(16,4) NOT NULL,
    method TEXT,
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE payment_allocations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_payment_id UUID NOT NULL REFERENCES receipts_payments(id) ON DELETE CASCADE,
    target_type TEXT NOT NULL, -- RECEIVABLE / PAYABLE
    target_id UUID NOT NULL,
    amount NUMERIC(16,4) NOT NULL
);

CREATE TABLE expenses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    expense_no TEXT NOT NULL UNIQUE,
    category TEXT NOT NULL,
    amount NUMERIC(16,4) NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE labor_reconciliations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    reconcile_no TEXT NOT NULL UNIQUE,
    supplier_id UUID NOT NULL REFERENCES suppliers(id),
    settlement_id UUID,
    amount NUMERIC(16,4) NOT NULL,
    status TEXT NOT NULL DEFAULT 'OPEN',
    remark TEXT,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 单据编号序列表（按前缀 + 年月生成流水）
CREATE TABLE doc_sequences (
    prefix TEXT NOT NULL,
    period TEXT NOT NULL,
    last_no BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (prefix, period)
);
