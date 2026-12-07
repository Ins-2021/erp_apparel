-- 0004 报工、报工码、审核、返工、补做需求

-- 报工码：由服务端随机签发并绑定生产单规格
CREATE TABLE IF NOT EXISTS report_codes (
    code                  TEXT PRIMARY KEY,
    production_order_id   UUID NOT NULL REFERENCES production_orders(id),
    production_order_spec_id UUID NOT NULL REFERENCES production_order_specs(id),
    is_active             BOOLEAN NOT NULL DEFAULT TRUE,
    created_by            UUID,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_report_codes_spec ON report_codes(production_order_spec_id);

-- 报工
CREATE TABLE IF NOT EXISTS work_reports (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_no                TEXT NOT NULL UNIQUE,
    production_order_id      UUID NOT NULL REFERENCES production_orders(id),
    production_order_spec_id UUID NOT NULL REFERENCES production_order_specs(id),
    process_id               UUID REFERENCES processes(id),
    process_name_snapshot    TEXT NOT NULL DEFAULT '',
    employee_id              UUID NOT NULL REFERENCES employees(id),
    employee_no_snapshot     TEXT NOT NULL DEFAULT '',
    employee_name_snapshot   TEXT NOT NULL DEFAULT '',
    group_id_snapshot        UUID,
    occurred_at              TIMESTAMPTZ NOT NULL,
    qty                      INT NOT NULL CHECK (qty > 0),
    remark                   TEXT NOT NULL DEFAULT '',
    source                   TEXT NOT NULL CHECK (source IN ('SCAN','LEADER')),
    status                   TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','REVIEWED')),
    review_qty_ok            INT,
    review_qty_rework        INT,
    review_qty_scrap         INT,
    rate_id                  UUID,
    rate_amount              NUMERIC(12,4),
    wage_state               TEXT NOT NULL DEFAULT 'PRICED' CHECK (wage_state IN ('PRICED','PENDING_PRICE')),
    idempotency_key          TEXT UNIQUE,
    version                  INT NOT NULL DEFAULT 0,
    created_by               UUID,
    reviewed_by              UUID,
    reviewed_at              TIMESTAMPTZ,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at               TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chk_review_sum CHECK (
        status <> 'REVIEWED' OR (review_qty_ok + review_qty_rework + review_qty_scrap) = qty
    )
);
CREATE INDEX IF NOT EXISTS idx_reports_status ON work_reports(status);
CREATE INDEX IF NOT EXISTS idx_reports_employee ON work_reports(employee_id);
CREATE INDEX IF NOT EXISTS idx_reports_order ON work_reports(production_order_id);
CREATE INDEX IF NOT EXISTS idx_reports_occurred ON work_reports(occurred_at);

-- 返工任务（审核产生返修数量时，在同一事务内建立）
CREATE TABLE IF NOT EXISTS rework_tasks (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    task_no                  TEXT NOT NULL UNIQUE,
    source_report_id         UUID NOT NULL REFERENCES work_reports(id),
    production_order_id      UUID NOT NULL REFERENCES production_orders(id),
    production_order_spec_id UUID NOT NULL REFERENCES production_order_specs(id),
    process_id               UUID REFERENCES processes(id),
    qty                      INT NOT NULL CHECK (qty > 0),
    status                   TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','DONE')),
    ok_qty                   INT,
    scrap_qty                INT,
    version                  INT NOT NULL DEFAULT 0,
    created_by               UUID,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at               TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chk_rework_done CHECK (
        status <> 'DONE' OR (ok_qty IS NOT NULL AND scrap_qty IS NOT NULL AND ok_qty + scrap_qty = qty)
    )
);

-- 返工报废补做需求（不修改生产单原始计划数量）
CREATE TABLE IF NOT EXISTS remake_requirements (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    rework_task_id           UUID NOT NULL REFERENCES rework_tasks(id),
    production_order_id      UUID NOT NULL REFERENCES production_orders(id),
    production_order_spec_id UUID NOT NULL REFERENCES production_order_specs(id),
    qty                      INT NOT NULL CHECK (qty > 0),
    remark                   TEXT NOT NULL DEFAULT '',
    created_by               UUID,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT now()
);
