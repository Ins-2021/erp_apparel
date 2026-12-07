-- 0009 基础财务：来源候选、应收应付、收付款分配、费用、人工对账

-- 财务来源候选（待核对；确认前不计入正式余额）
CREATE TABLE IF NOT EXISTS finance_candidates (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    candidate_no          TEXT NOT NULL UNIQUE,
    kind                  TEXT NOT NULL CHECK (kind IN
                          ('PURCHASE_PAYABLE','SALES_RECEIVABLE','OUTSOURCE_PAYABLE','SALES_RETURN_ADJUST')),
    source_type           TEXT NOT NULL,
    source_id             UUID,
    source_no             TEXT NOT NULL DEFAULT '',
    source_line_id        UUID,
    partner_type          TEXT NOT NULL CHECK (partner_type IN ('SUPPLIER','CUSTOMER','OUTSOURCE')),
    partner_id            UUID,
    partner_name_snapshot TEXT NOT NULL DEFAULT '',
    source_date           DATE NOT NULL,
    qty                   NUMERIC(16,3) NOT NULL DEFAULT 0,
    unit_price            NUMERIC(12,4) NOT NULL DEFAULT 0,
    amount                NUMERIC(14,4) NOT NULL DEFAULT 0,     -- 负数表示调整/冲减
    status                TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','CONFIRMED','IGNORED')),
    ignore_reason         TEXT NOT NULL DEFAULT '',
    confirmed_by          UUID,
    confirmed_at          TIMESTAMPTZ,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (source_type, source_line_id, kind)                   -- 每个来源行只生成一次候选
);

-- 应收/应付往来项
CREATE TABLE IF NOT EXISTS receivables_payables (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    kind                  TEXT NOT NULL CHECK (kind IN ('AR','AP')),
    partner_type          TEXT NOT NULL CHECK (partner_type IN ('SUPPLIER','CUSTOMER','OUTSOURCE')),
    partner_id            UUID,
    partner_name_snapshot TEXT NOT NULL DEFAULT '',
    amount                NUMERIC(14,4) NOT NULL,
    settled_amount        NUMERIC(14,4) NOT NULL DEFAULT 0,
    source_date           DATE NOT NULL,
    due_date              DATE,
    source_candidate_id   UUID REFERENCES finance_candidates(id),
    status                TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN','SETTLED')),
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_rp_partner ON receivables_payables(partner_type, partner_id, status);

-- 收付款（保存即资金事实，不设草稿；更正通过关联原单的反向单）
CREATE TABLE IF NOT EXISTS payments (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_no            TEXT NOT NULL UNIQUE,
    direction             TEXT NOT NULL CHECK (direction IN ('RECEIPT','PAYMENT')),
    partner_type          TEXT NOT NULL CHECK (partner_type IN ('SUPPLIER','CUSTOMER','OUTSOURCE')),
    partner_id            UUID,
    partner_name_snapshot TEXT NOT NULL DEFAULT '',
    amount                NUMERIC(14,4) NOT NULL CHECK (amount > 0),
    occurred_on           DATE NOT NULL,
    remark                TEXT NOT NULL DEFAULT '',
    reversed_payment_id   UUID REFERENCES payments(id),           -- 指向被更正的原单
    created_by            UUID,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS payment_allocations (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_id UUID NOT NULL REFERENCES payments(id) ON DELETE CASCADE,
    rp_id      UUID NOT NULL REFERENCES receivables_payables(id),
    amount     NUMERIC(14,4) NOT NULL CHECK (amount > 0)
);
CREATE INDEX IF NOT EXISTS idx_payalloc_payment ON payment_allocations(payment_id);

-- 日常费用（形成待结应付，不表示已付款）
CREATE TABLE IF NOT EXISTS expenses (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    expense_no     TEXT NOT NULL UNIQUE,
    expense_date   DATE NOT NULL,
    category       TEXT NOT NULL,
    counterparty   TEXT NOT NULL DEFAULT '',
    summary        TEXT NOT NULL DEFAULT '',
    amount         NUMERIC(14,4) NOT NULL CHECK (amount > 0),
    due_date       DATE,
    status         TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','SETTLED')),
    created_by     UUID,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 人工对账（保存系统期初、期间往来、期间收付款、系统期末、对方余额及差异快照；不可编辑删除）
CREATE TABLE IF NOT EXISTS reconciliations (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    reconciliation_no   TEXT NOT NULL UNIQUE,
    partner_type        TEXT NOT NULL CHECK (partner_type IN ('SUPPLIER','CUSTOMER','OUTSOURCE')),
    partner_id          UUID,
    partner_name_snapshot TEXT NOT NULL DEFAULT '',
    period_start        DATE NOT NULL,
    period_end          DATE NOT NULL,
    opening             NUMERIC(14,4) NOT NULL DEFAULT 0,
    period_activity     NUMERIC(14,4) NOT NULL DEFAULT 0,
    period_settled      NUMERIC(14,4) NOT NULL DEFAULT 0,
    closing             NUMERIC(14,4) NOT NULL DEFAULT 0,
    counterparty_balance NUMERIC(14,4) NOT NULL DEFAULT 0,
    diff                NUMERIC(14,4) NOT NULL DEFAULT 0,
    snapshot            JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_by          UUID,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
