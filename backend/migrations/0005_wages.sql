-- 0005 计件单价、月度工资结算、补差

-- 计件单价（带生效时间的版本记录；同一生效时间的更正新增版本，不覆盖原版本）
CREATE TABLE IF NOT EXISTS piece_rates (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    style_id         UUID NOT NULL REFERENCES styles(id),
    process_id       UUID NOT NULL REFERENCES processes(id),
    amount           NUMERIC(12,4) NOT NULL CHECK (amount >= 0),
    effective_from   TIMESTAMPTZ NOT NULL,        -- 北京时间，精确到分钟
    zero_confirmed   BOOLEAN NOT NULL DEFAULT FALSE, -- 零元须明确确认
    remark           TEXT NOT NULL DEFAULT '',
    created_by       UUID,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_piece_rates_lookup
    ON piece_rates(style_id, process_id, effective_from DESC, created_at DESC);

-- 月度结算单（每个自然月仅一张，仅可结算已结束月份）
CREATE TABLE IF NOT EXISTS wage_settlements (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_no  TEXT NOT NULL UNIQUE,
    month          TEXT NOT NULL UNIQUE,           -- 'YYYY-MM' 北京时间自然月
    status         TEXT NOT NULL DEFAULT 'PENDING_REVIEW' CHECK (status IN ('PENDING_REVIEW','LOCKED')),
    total_amount   NUMERIC(14,4) NOT NULL DEFAULT 0,
    item_count     INT NOT NULL DEFAULT 0,
    generated_by   UUID,
    generated_at   TIMESTAMPTZ,
    locked_by      UUID,
    locked_at      TIMESTAMPTZ,
    version        INT NOT NULL DEFAULT 0
);

-- 结算明细（按员工 × 款号 × 工序汇总合格数量）
CREATE TABLE IF NOT EXISTS wage_settlement_items (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_id        UUID NOT NULL REFERENCES wage_settlements(id) ON DELETE CASCADE,
    employee_id          UUID NOT NULL REFERENCES employees(id),
    employee_no_snapshot TEXT NOT NULL DEFAULT '',
    employee_name_snapshot TEXT NOT NULL DEFAULT '',
    style_id             UUID,
    style_no_snapshot    TEXT NOT NULL DEFAULT '',
    process_id           UUID,
    process_name_snapshot TEXT NOT NULL DEFAULT '',
    ok_qty               INT NOT NULL,
    rate_amount          NUMERIC(12,4) NOT NULL,
    amount               NUMERIC(14,4) NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wage_items_settlement ON wage_settlement_items(settlement_id);

-- 员工补差单（锁定后发现差异时使用，可正可负，原结算金额不变）
CREATE TABLE IF NOT EXISTS wage_supplements (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_id        UUID NOT NULL REFERENCES wage_settlements(id),
    employee_id          UUID NOT NULL REFERENCES employees(id),
    employee_name_snapshot TEXT NOT NULL DEFAULT '',
    amount               NUMERIC(14,4) NOT NULL,
    reason               TEXT NOT NULL,
    created_by           UUID,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);
