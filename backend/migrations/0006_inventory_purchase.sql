-- 0006 材料库存、采购收货、领退料、调拨、盘点

-- 材料各仓结存（只能由已过账单据及流水形成）
CREATE TABLE IF NOT EXISTS material_stocks (
    warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    material_id  UUID NOT NULL REFERENCES materials(id),
    qty          NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (qty >= 0),
    version      INT NOT NULL DEFAULT 0,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (warehouse_id, material_id)
);

-- 材料库存流水（来源可追溯）
CREATE TABLE IF NOT EXISTS inventory_ledger (
    id            BIGSERIAL PRIMARY KEY,
    warehouse_id  UUID NOT NULL REFERENCES warehouses(id),
    material_id   UUID NOT NULL REFERENCES materials(id),
    direction     TEXT NOT NULL CHECK (direction IN ('IN','OUT')),
    qty           NUMERIC(16,3) NOT NULL,
    balance_after NUMERIC(16,3) NOT NULL,
    source_type   TEXT NOT NULL,
    source_id     UUID,
    source_no     TEXT NOT NULL DEFAULT '',
    remark        TEXT NOT NULL DEFAULT '',
    created_by    UUID,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_ledger_material ON inventory_ledger(warehouse_id, material_id, id);

-- 采购订单
CREATE TABLE IF NOT EXISTS purchase_orders (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no               TEXT NOT NULL UNIQUE,
    supplier_id            UUID NOT NULL REFERENCES suppliers(id),
    supplier_code_snapshot TEXT NOT NULL DEFAULT '',
    supplier_name_snapshot TEXT NOT NULL DEFAULT '',
    status                 TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','CONFIRMED','CLOSED')),
    remark                 TEXT NOT NULL DEFAULT '',
    version                INT NOT NULL DEFAULT 0,
    created_by             UUID,
    confirmed_at           TIMESTAMPTZ,
    closed_at              TIMESTAMPTZ,
    created_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at             TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS purchase_order_lines (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    purchase_order_id      UUID NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
    material_id            UUID NOT NULL REFERENCES materials(id),
    material_code_snapshot TEXT NOT NULL DEFAULT '',
    material_name_snapshot TEXT NOT NULL DEFAULT '',
    unit_snapshot          TEXT NOT NULL DEFAULT '',
    order_qty              NUMERIC(16,3) NOT NULL CHECK (order_qty > 0),
    unit_price             NUMERIC(12,4) NOT NULL CHECK (unit_price >= 0),
    received_qty           NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (received_qty >= 0),
    version                INT NOT NULL DEFAULT 0,
    UNIQUE (purchase_order_id, material_id)
);

-- 采购收货
CREATE TABLE IF NOT EXISTS purchase_receipts (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_no        TEXT NOT NULL UNIQUE,
    purchase_order_id UUID NOT NULL REFERENCES purchase_orders(id),
    warehouse_id      UUID NOT NULL REFERENCES warehouses(id),
    status            TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED','REVERSED')),
    idempotency_key   TEXT UNIQUE,
    remark            TEXT NOT NULL DEFAULT '',
    version           INT NOT NULL DEFAULT 0,
    created_by        UUID,
    posted_at         TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS purchase_receipt_lines (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_id              UUID NOT NULL REFERENCES purchase_receipts(id) ON DELETE CASCADE,
    purchase_order_line_id  UUID NOT NULL REFERENCES purchase_order_lines(id),
    material_id             UUID NOT NULL REFERENCES materials(id),
    qty                     NUMERIC(16,3) NOT NULL CHECK (qty > 0),
    unit_price              NUMERIC(12,4) NOT NULL CHECK (unit_price >= 0),
    reversed_qty            NUMERIC(16,3) NOT NULL DEFAULT 0 CHECK (reversed_qty >= 0)
);

-- 采购收货冲销（关联原收货，不覆盖原记录）
CREATE TABLE IF NOT EXISTS purchase_receipt_reversals (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    reversal_no     TEXT NOT NULL UNIQUE,
    receipt_id      UUID NOT NULL REFERENCES purchase_receipts(id),
    idempotency_key TEXT UNIQUE,
    reason          TEXT NOT NULL,
    created_by      UUID,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS purchase_receipt_reversal_lines (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    reversal_id       UUID NOT NULL REFERENCES purchase_receipt_reversals(id) ON DELETE CASCADE,
    receipt_line_id   UUID NOT NULL REFERENCES purchase_receipt_lines(id),
    qty               NUMERIC(16,3) NOT NULL CHECK (qty > 0)
);

-- 生产领料 / 退料
CREATE TABLE IF NOT EXISTS material_issues (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_no            TEXT NOT NULL UNIQUE,
    production_order_id UUID REFERENCES production_orders(id),
    warehouse_id        UUID NOT NULL REFERENCES warehouses(id),
    status              TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED','REVERSED')),
    idempotency_key     TEXT UNIQUE,
    remark              TEXT NOT NULL DEFAULT '',
    version             INT NOT NULL DEFAULT 0,
    created_by          UUID,
    posted_at           TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS material_issue_lines (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_id    UUID NOT NULL REFERENCES material_issues(id) ON DELETE CASCADE,
    material_id UUID NOT NULL REFERENCES materials(id),
    qty         NUMERIC(16,3) NOT NULL CHECK (qty > 0)
);

CREATE TABLE IF NOT EXISTS material_returns (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_no           TEXT NOT NULL UNIQUE,
    production_order_id UUID REFERENCES production_orders(id),
    warehouse_id        UUID NOT NULL REFERENCES warehouses(id),
    source_issue_id     UUID REFERENCES material_issues(id),
    status              TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    idempotency_key     TEXT UNIQUE,
    remark              TEXT NOT NULL DEFAULT '',
    version             INT NOT NULL DEFAULT 0,
    created_by          UUID,
    posted_at           TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS material_return_lines (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_id   UUID NOT NULL REFERENCES material_returns(id) ON DELETE CASCADE,
    material_id UUID NOT NULL REFERENCES materials(id),
    qty         NUMERIC(16,3) NOT NULL CHECK (qty > 0)
);

-- 仓间调拨
CREATE TABLE IF NOT EXISTS stock_transfers (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_no       TEXT NOT NULL UNIQUE,
    from_warehouse_id UUID NOT NULL REFERENCES warehouses(id),
    to_warehouse_id   UUID NOT NULL REFERENCES warehouses(id),
    status            TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    idempotency_key   TEXT UNIQUE,
    remark            TEXT NOT NULL DEFAULT '',
    version           INT NOT NULL DEFAULT 0,
    created_by        UUID,
    posted_at         TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chk_transfer_wh CHECK (from_warehouse_id <> to_warehouse_id)
);
CREATE TABLE IF NOT EXISTS stock_transfer_lines (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_id UUID NOT NULL REFERENCES stock_transfers(id) ON DELETE CASCADE,
    material_id UUID NOT NULL REFERENCES materials(id),
    qty         NUMERIC(16,3) NOT NULL CHECK (qty > 0)
);

-- 盘点
CREATE TABLE IF NOT EXISTS stocktakes (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    stocktake_no  TEXT NOT NULL UNIQUE,
    warehouse_id  UUID NOT NULL REFERENCES warehouses(id),
    status        TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    version       INT NOT NULL DEFAULT 0,
    created_by    UUID,
    posted_at     TIMESTAMPTZ,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS stocktake_lines (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    stocktake_id  UUID NOT NULL REFERENCES stocktakes(id) ON DELETE CASCADE,
    material_id   UUID NOT NULL REFERENCES materials(id),
    book_qty      NUMERIC(16,3) NOT NULL,
    actual_qty    NUMERIC(16,3) NOT NULL,
    diff_qty      NUMERIC(16,3) NOT NULL
);
