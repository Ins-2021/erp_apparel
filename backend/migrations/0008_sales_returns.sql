-- 0008 客户销售、配货、发货、替代规格发货、退货与换货

-- 销售订单
CREATE TABLE IF NOT EXISTS sales_orders (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_no               TEXT NOT NULL UNIQUE,
    customer_id            UUID NOT NULL REFERENCES customers(id),
    customer_code_snapshot TEXT NOT NULL DEFAULT '',
    customer_name_snapshot TEXT NOT NULL DEFAULT '',
    status                 TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','CONFIRMED','CLOSED')),
    remark                 TEXT NOT NULL DEFAULT '',
    version                INT NOT NULL DEFAULT 0,
    created_by             UUID,
    confirmed_at           TIMESTAMPTZ,
    closed_at              TIMESTAMPTZ,
    created_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at             TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 销售规格明细行（同订单同规格只能一行）
CREATE TABLE IF NOT EXISTS sales_order_lines (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sales_order_id     UUID NOT NULL REFERENCES sales_orders(id) ON DELETE CASCADE,
    style_id           UUID NOT NULL REFERENCES styles(id),
    color_id           UUID NOT NULL REFERENCES colors(id),
    size_id            UUID NOT NULL REFERENCES sizes(id),
    style_no_snapshot  TEXT NOT NULL DEFAULT '',
    color_name_snapshot TEXT NOT NULL DEFAULT '',
    size_name_snapshot TEXT NOT NULL DEFAULT '',
    demand_qty         INT NOT NULL CHECK (demand_qty > 0),
    unit_price         NUMERIC(12,4) NOT NULL CHECK (unit_price >= 0),
    allocated_qty      INT NOT NULL DEFAULT 0,
    shipped_qty        INT NOT NULL DEFAULT 0,
    version            INT NOT NULL DEFAULT 0,
    UNIQUE (sales_order_id, style_id, color_id, size_id)
);

-- 配货单（一次指定一个启用仓库；确认后形成软预留）
CREATE TABLE IF NOT EXISTS allocations (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_no  TEXT NOT NULL UNIQUE,
    sales_order_id UUID NOT NULL REFERENCES sales_orders(id),
    warehouse_id   UUID NOT NULL REFERENCES warehouses(id),
    status         TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','CONFIRMED','CANCELLED')),
    remark         TEXT NOT NULL DEFAULT '',
    version        INT NOT NULL DEFAULT 0,
    created_by     UUID,
    confirmed_at   TIMESTAMPTZ,
    cancelled_at   TIMESTAMPTZ,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS allocation_lines (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_id        UUID NOT NULL REFERENCES allocations(id) ON DELETE CASCADE,
    sales_order_line_id  UUID NOT NULL REFERENCES sales_order_lines(id),
    style_id             UUID NOT NULL,
    color_id             UUID NOT NULL,
    size_id              UUID NOT NULL,
    allocated_qty        INT NOT NULL CHECK (allocated_qty > 0),
    shipped_qty          INT NOT NULL DEFAULT 0,
    cancelled_qty        INT NOT NULL DEFAULT 0
);

-- 发货单（关联已确认配货；支持分批发货；支持替代规格）
CREATE TABLE IF NOT EXISTS shipments (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    shipment_no     TEXT NOT NULL UNIQUE,
    allocation_id   UUID NOT NULL REFERENCES allocations(id),
    sales_order_id  UUID NOT NULL REFERENCES sales_orders(id),
    customer_id     UUID NOT NULL REFERENCES customers(id),
    warehouse_id    UUID NOT NULL REFERENCES warehouses(id),
    status          TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    idempotency_key TEXT UNIQUE,
    remark          TEXT NOT NULL DEFAULT '',
    version         INT NOT NULL DEFAULT 0,
    created_by      UUID,
    posted_at       TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS shipment_lines (
    id                          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    shipment_id                 UUID NOT NULL REFERENCES shipments(id) ON DELETE CASCADE,
    allocation_line_id          UUID REFERENCES allocation_lines(id),
    original_sales_order_line_id UUID REFERENCES sales_order_lines(id),  -- 原需求规格（替代时保留）
    original_style_no_snapshot  TEXT NOT NULL DEFAULT '',
    original_color_name_snapshot TEXT NOT NULL DEFAULT '',
    original_size_name_snapshot TEXT NOT NULL DEFAULT '',
    actual_style_id             UUID NOT NULL,
    actual_color_id             UUID NOT NULL,
    actual_size_id              UUID NOT NULL,
    actual_style_no_snapshot    TEXT NOT NULL DEFAULT '',
    actual_color_name_snapshot  TEXT NOT NULL DEFAULT '',
    actual_size_name_snapshot   TEXT NOT NULL DEFAULT '',
    actual_qty                  INT NOT NULL CHECK (actual_qty > 0),
    unit_price                  NUMERIC(12,4) NOT NULL CHECK (unit_price >= 0),
    is_substitution             BOOLEAN NOT NULL DEFAULT FALSE,
    substitution_reason         TEXT NOT NULL DEFAULT '',
    customer_confirmed          TEXT NOT NULL DEFAULT ''    -- 替代需客户确认信息
);
CREATE INDEX IF NOT EXISTS idx_shipment_lines_shipment ON shipment_lines(shipment_id);

-- 销售退货单（关联原销售发货单）
CREATE TABLE IF NOT EXISTS sales_returns (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_no      TEXT NOT NULL UNIQUE,
    shipment_id    UUID NOT NULL REFERENCES shipments(id),
    customer_id    UUID NOT NULL REFERENCES customers(id),
    warehouse_id   UUID REFERENCES warehouses(id),
    status         TEXT NOT NULL DEFAULT 'DRAFT'
                   CHECK (status IN ('DRAFT','RECEIVED','ACCEPTED')),
    idempotency_key TEXT UNIQUE,
    reason         TEXT NOT NULL DEFAULT '',
    version        INT NOT NULL DEFAULT 0,
    created_by     UUID,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS sales_return_lines (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_id               UUID NOT NULL REFERENCES sales_returns(id) ON DELETE CASCADE,
    shipment_line_id        UUID NOT NULL REFERENCES shipment_lines(id),
    original_style_no_snapshot  TEXT NOT NULL DEFAULT '',
    original_color_name_snapshot TEXT NOT NULL DEFAULT '',
    original_size_name_snapshot  TEXT NOT NULL DEFAULT '',
    returned_style_id       UUID NOT NULL,
    returned_color_id       UUID NOT NULL,
    returned_size_id        UUID NOT NULL,
    qty                     INT NOT NULL CHECK (qty > 0),
    accepted_qty            INT NOT NULL DEFAULT 0
);

-- 退货验收（待验收 → 可用 / 次品 / 报废 分流）
CREATE TABLE IF NOT EXISTS return_acceptances (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_id     UUID NOT NULL REFERENCES sales_returns(id),
    warehouse_id  UUID NOT NULL REFERENCES warehouses(id),
    idempotency_key TEXT UNIQUE,
    created_by    UUID,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS return_acceptance_lines (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    acceptance_id     UUID NOT NULL REFERENCES return_acceptances(id) ON DELETE CASCADE,
    return_line_id    UUID NOT NULL REFERENCES sales_return_lines(id),
    qty_available     INT NOT NULL DEFAULT 0 CHECK (qty_available >= 0),
    qty_defect        INT NOT NULL DEFAULT 0 CHECK (qty_defect >= 0),
    qty_scrap         INT NOT NULL DEFAULT 0 CHECK (qty_scrap >= 0)
);
-- 退回成品待验收状态（验收前不参与可用量或配货）
CREATE TABLE IF NOT EXISTS return_pending_stock (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_id     UUID NOT NULL REFERENCES sales_returns(id),
    return_line_id UUID NOT NULL REFERENCES sales_return_lines(id),
    style_id      UUID NOT NULL,
    color_id      UUID NOT NULL,
    size_id       UUID NOT NULL,
    qty           INT NOT NULL CHECK (qty > 0),
    accepted_qty  INT NOT NULL DEFAULT 0
);

-- 换货（关联原发货的换货记录，建立替代商品的新发货明细）
CREATE TABLE IF NOT EXISTS exchanges (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    exchange_no      TEXT NOT NULL UNIQUE,
    return_id        UUID NOT NULL REFERENCES sales_returns(id),
    shipment_id      UUID NOT NULL REFERENCES shipments(id),
    customer_id      UUID NOT NULL REFERENCES customers(id),
    warehouse_id     UUID NOT NULL REFERENCES warehouses(id),
    status           TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT','POSTED')),
    idempotency_key  TEXT UNIQUE,
    version          INT NOT NULL DEFAULT 0,
    created_by       UUID,
    posted_at        TIMESTAMPTZ,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS exchange_lines (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    exchange_id           UUID NOT NULL REFERENCES exchanges(id) ON DELETE CASCADE,
    return_line_id        UUID NOT NULL REFERENCES sales_return_lines(id),
    returned_style_id     UUID NOT NULL,
    returned_color_id     UUID NOT NULL,
    returned_size_id      UUID NOT NULL,
    exchange_style_id     UUID NOT NULL,
    exchange_color_id     UUID NOT NULL,
    exchange_size_id      UUID NOT NULL,
    qty                   INT NOT NULL CHECK (qty > 0),
    unit_price            NUMERIC(12,4) NOT NULL DEFAULT 0,
    price_diff            NUMERIC(14,4) NOT NULL DEFAULT 0,
    customer_confirmed    TEXT NOT NULL DEFAULT ''
);
