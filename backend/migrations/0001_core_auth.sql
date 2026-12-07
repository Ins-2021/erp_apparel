-- 0001 核心：角色、账号、组别、员工、审计、幂等
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 固定业务角色（系统不提供用户自行编辑角色权限的能力）
CREATE TABLE IF NOT EXISTS roles (
    code        TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT ''
);

-- 生产组别
CREATE TABLE IF NOT EXISTS groups (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    is_active  BOOLEAN NOT NULL DEFAULT TRUE,
    version    INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 账号（登录身份，与员工身份分开管理）
CREATE TABLE IF NOT EXISTS accounts (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username             TEXT NOT NULL UNIQUE,
    display_name         TEXT NOT NULL,
    password_hash        TEXT NOT NULL,
    must_change_password BOOLEAN NOT NULL DEFAULT TRUE,
    is_active            BOOLEAN NOT NULL DEFAULT TRUE,
    version              INT NOT NULL DEFAULT 0,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 账号-角色（一个账号可拥有多个角色，权限按角色合并）
CREATE TABLE IF NOT EXISTS account_roles (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    role_code  TEXT NOT NULL REFERENCES roles(code),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, role_code)
);

-- 账号-组别数据范围（组长授权关系；移除组长角色后保留，重新授予即恢复）
CREATE TABLE IF NOT EXISTS account_groups (
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    group_id   UUID NOT NULL REFERENCES groups(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, group_id)
);

-- 员工（员工编号 = 中国大陆手机号）
CREATE TABLE IF NOT EXISTS employees (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    employee_no TEXT NOT NULL UNIQUE,               -- 11 位手机号
    name        TEXT NOT NULL,
    group_id    UUID REFERENCES groups(id),
    account_id  UUID REFERENCES accounts(id),        -- 可绑定登录账号
    is_active   BOOLEAN NOT NULL DEFAULT TRUE,
    remark      TEXT NOT NULL DEFAULT '',
    version     INT NOT NULL DEFAULT 0,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_employees_group ON employees(group_id);

-- 审计日志：关键创建/修改/确认/过账/审核/忽略/冲销/结算/补差/权限变更
CREATE TABLE IF NOT EXISTS audit_logs (
    id              BIGSERIAL PRIMARY KEY,
    actor_id        UUID,
    actor_name      TEXT NOT NULL DEFAULT '',
    action          TEXT NOT NULL,
    entity_type     TEXT NOT NULL,
    entity_id       TEXT,
    before_snapshot JSONB,
    after_snapshot  JSONB,
    detail          JSONB,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_audit_entity ON audit_logs(entity_type, entity_id);

-- 幂等记录：报工、收货、外协收货、收付款等可重试请求
CREATE TABLE IF NOT EXISTS idempotency_records (
    key             TEXT PRIMARY KEY,
    account_id      UUID NOT NULL,
    endpoint        TEXT NOT NULL,
    request_hash    TEXT NOT NULL,
    response_status INT,
    response_body   JSONB,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO roles (code, name, description) VALUES
    ('ADMIN',        '系统管理员', '管理账号与固定角色，维护基础资料，可查看工资'),
    ('PROD_MANAGER', '生产主管',   '全厂生产与员工资料、生产/裁床/返工/库存/经营操作'),
    ('TEAM_LEADER',  '组长',       '授权组别内生产与员工资料、代录报工、返工'),
    ('WORKER',       '工人',       '本人扫码报工并查看本人相关信息'),
    ('FINANCE',      '财务',       '工资与基础财务数据、收付款、费用与对账')
ON CONFLICT (code) DO NOTHING;
