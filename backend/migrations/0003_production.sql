-- 0003 生产单、规格行、裁床

-- 生产单
CREATE TABLE IF NOT EXISTS production_orders (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no           TEXT NOT NULL UNIQUE,
    source             TEXT NOT NULL CHECK (source IN ('ORDER','STOCK','REORDER')), -- 接单生产/自主备货/返单补货
    flow               TEXT NOT NULL DEFAULT 'QUICK' CHECK (flow IN ('QUICK','STANDARD')),
    style_id           UUID REFERENCES styles(id),
    style_no_snapshot  TEXT NOT NULL,
    style_name_snapshot TEXT NOT NULL DEFAULT '',
    plan_due_date      DATE,                       -- 标准流程要求填写
    status             TEXT NOT NULL DEFAULT 'DRAFT'
                       CHECK (status IN ('DRAFT','CONFIRMED','CLOSED','CANCELLED')),
    remark             TEXT NOT NULL DEFAULT '',
    version            INT NOT NULL DEFAULT 0,
    created_by         UUID,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chk_standard_flow_due CHECK (flow <> 'STANDARD' OR plan_due_date IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS idx_prod_order_status ON production_orders(status);

-- 规格行（颜色 × 尺码，每规格独立业务行）
CREATE TABLE IF NOT EXISTS production_order_specs (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    production_order_id   UUID NOT NULL REFERENCES production_orders(id) ON DELETE CASCADE,
    color_id              UUID REFERENCES colors(id),
    color_code_snapshot   TEXT NOT NULL DEFAULT '',
    color_name_snapshot   TEXT NOT NULL DEFAULT '',
    size_id               UUID REFERENCES sizes(id),
    size_code_snapshot    TEXT NOT NULL DEFAULT '',
    size_name_snapshot    TEXT NOT NULL DEFAULT '',
    plan_qty              INT NOT NULL DEFAULT 0 CHECK (plan_qty >= 0),
    version               INT NOT NULL DEFAULT 0,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (production_order_id, color_id, size_id)
);
CREATE INDEX IF NOT EXISTS idx_prod_specs_order ON production_order_specs(production_order_id);

-- 显式分配组别 / 员工
CREATE TABLE IF NOT EXISTS production_order_assignments (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    production_order_id UUID NOT NULL REFERENCES production_orders(id) ON DELETE CASCADE,
    group_id            UUID REFERENCES groups(id),
    employee_id         UUID REFERENCES employees(id),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (production_order_id, group_id, employee_id)
);
CREATE INDEX IF NOT EXISTS idx_prod_assign_order ON production_order_assignments(production_order_id);

-- 裁床任务
CREATE TABLE IF NOT EXISTS cutting_tasks (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    task_no             TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    style_no_snapshot   TEXT NOT NULL,
    plan_cut_qty        INT NOT NULL CHECK (plan_cut_qty > 0),
    actual_cut_qty      INT CHECK (actual_cut_qty IS NULL OR actual_cut_qty >= 0),
    status              TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','COMPLETED')),
    remark              TEXT NOT NULL DEFAULT '',
    completed_at        TIMESTAMPTZ,
    version             INT NOT NULL DEFAULT 0,
    created_by          UUID,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_cutting_order ON cutting_tasks(production_order_id);

-- 裁床更正记录（不覆盖已完成实裁数）
CREATE TABLE IF NOT EXISTS cutting_corrections (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    cutting_task_id UUID NOT NULL REFERENCES cutting_tasks(id),
    delta_qty       INT NOT NULL,
    reason          TEXT NOT NULL,
    created_by      UUID,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
