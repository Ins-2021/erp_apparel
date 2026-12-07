-- 0007 外协加工、成品库存与生产入库

-- 外协加工单（每张单处理一种物料）
CREATE TABLE IF NOT EXISTS outsource_orders (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no               TEXT NOT NULL UNIQUE,
    production_order_id    UUID REFERENCES production_orders(id),
    partner_id             UUID REFERENCES outsource_partners(id),
    partner_name_snapshot  TEXT NOT NULL DEFAULT '',
    material_id            UUID NOT NULL REFERENCES materials(id),
    material_code_snapshot TEXT NOT NULL DEFAULT '',
    material_name_snapshot TEXT NOT NULL DEFAULT '',
    unit_snapshot          TEXT NOT NULL DEFAULT '',
    unit_price             NUMERIC(12,4) NOT NULL DEFAULT 0 CHECK (unit_price >= 0),
    status                 TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','ISSUED','CLOSED')),
    remark                 TEXT NOT NULL DEFAULT '',
    version                INT NOT NULL DEFAULT 0,
    created_by             UUID,
    created_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at             TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 外协发出（显式过账，扣减材料库存并记录在外加工）
CREATE TABLE IF NOT EXISTS outsource_issues (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_no           TEXT NOT NULL UNIQUE,
    outsource_order_id UUID NOT NULL REFERENCES outsource_orders(id),
    warehouse_id       UUID NOT NULL REFERENCES warehouses(id),
    qty                NUMERIC(16,3) NOT NULL CHECK (qty > 0),
    status             TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED','REVERSED')),
    idempotency_key    TEXT UNIQUE,
    version            INT NOT NULL DEFAULT 0,
    created_by         UUID,
    posted_at          TIMESTAMPTZ,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 外协收货（合格/次品/短少，短少不减少在外数量）
CREATE TABLE IF NOT EXISTS outsource_receipts (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_no         TEXT NOT NULL UNIQUE,
    outsource_order_id UUID NOT NULL REFERENCES outsource_orders(id),
    warehouse_id       UUID NOT NULL REFERENCES warehouses(id),
    ok_qty             NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (ok_qty >= 0),
    defect_qty         NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (defect_qty >= 0),
    shortage_qty       NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (shortage_qty >= 0),
    status             TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    idempotency_key    TEXT UNIQUE,
    version            INT NOT NULL DEFAULT 0,
    created_by         UUID,
    posted_at          TIMESTAMPTZ,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 外协次品待处理（独立待处理状态，不可作可用物料领用）
CREATE TABLE IF NOT EXISTS outsource_defects (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    outsource_order_id UUID NOT NULL REFERENCES outsource_orders(id),
    receipt_id     UUID NOT NULL REFERENCES outsource_receipts(id),
    material_id    UUID NOT NULL REFERENCES materials(id),
    qty            NUMERIC(16,3) NOT NULL CHECK (qty > 0),
    handled_qty    NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (handled_qty >= 0),
    status         TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','HANDLED')),
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 次品处理（退回外协返工 / 转厂内返工）
CREATE TABLE IF NOT EXISTS outsource_defect_handlings (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    defect_id       UUID NOT NULL REFERENCES outsource_defects(id),
    handling_type   TEXT NOT NULL CHECK (handling_type IN ('RETURN_OUTSOURCE','INHOUSE_REWORK')),
    qty             NUMERIC(16,3) NOT NULL CHECK (qty > 0),
    result          TEXT NOT NULL DEFAULT '',
    created_by      UUID,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 成品各仓结存（款号 × 颜色 × 尺码）
CREATE TABLE IF NOT EXISTS finished_stocks (
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    style_id     UUID NOT NULL REFERENCES styles(id),
    color_id     UUID NOT NULL REFERENCES colors(id),
    size_id      UUID NOT NULL REFERENCES sizes(id),
    qty          INT NOT NULL DEFAULT 0 CHECK (qty >= 0),
    version      INT NOT NULL DEFAULT 0,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (warehouse_id, style_id, color_id, size_id)
);

-- 成品库存流水
CREATE TABLE IF NOT EXISTS finished_ledger (
    id            BIGSERIAL PRIMARY KEY,
    warehouse_id  UUID NOT NULL REFERENCES warehouses(id),
    style_id      UUID NOT NULL,
    color_id      UUID NOT NULL,
    size_id       UUID NOT NULL,
    direction     TEXT NOT NULL CHECK (direction IN ('IN','OUT')),
    qty           INT NOT NULL,
    balance_after INT NOT NULL,
    source_type   TEXT NOT NULL,
    source_id     UUID,
    source_no     TEXT NOT NULL DEFAULT '',
    remark        TEXT NOT NULL DEFAULT '',
    created_by    UUID,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_fin_ledger_key ON finished_ledger(warehouse_id, style_id, color_id, size_id, id);

-- 成品入库单（关联有效生产单及规格行）
CREATE TABLE IF NOT EXISTS finished_inbounds (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    inbound_no          TEXT NOT NULL UNIQUE,
    production_order_id UUID NOT NULL REFERENCES production_orders(id),
    warehouse_id        UUID NOT NULL REFERENCES warehouses(id),
    status              TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    idempotency_key     TEXT UNIQUE,
    remark              TEXT NOT NULL DEFAULT '',
    version             INT NOT NULL DEFAULT 0,
    created_by          UUID,
    posted_at           TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS finished_inbound_lines (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    inbound_id               UUID NOT NULL REFERENCES finished_inbounds(id) ON DELETE CASCADE,
    production_order_spec_id UUID NOT NULL REFERENCES production_order_specs(id),
    style_id                 UUID NOT NULL,
    color_id                 UUID NOT NULL,
    size_id                  UUID NOT NULL,
    style_no_snapshot        TEXT NOT NULL DEFAULT '',
    color_name_snapshot      TEXT NOT NULL DEFAULT '',
    size_name_snapshot       TEXT NOT NULL DEFAULT '',
    qty                      INT NOT NULL CHECK (qty > 0),
    over_plan_reason         TEXT NOT NULL DEFAULT ''   -- 超过计划数量时必填
);
