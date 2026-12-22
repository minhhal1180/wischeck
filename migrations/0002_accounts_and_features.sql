-- Tài khoản, phiên đăng nhập (FR-AUTH), thông báo (FR-NTF), cảnh báo (FR-ALR), nhắc nhở (FR-RMD),
-- link người nhận (FR-RCV), hướng dẫn (FR-GUI), danh sách tổ chức được cấp phép (FR-SCM).

create table users (
    id           uuid primary key default gen_random_uuid(),
    email        text not null unique check (email = lower(email)),
    display_name text not null default '',
    role         text not null default 'MEMBER' check (role in ('MEMBER', 'DATA_OPS', 'ADMIN')),
    timezone     text not null default 'Asia/Tokyo',
    created_at   timestamptz not null default now()
);

-- Phiên phía server: chỉ lưu SHA-256 của token.
create table sessions (
    token_hash text primary key,
    user_id    uuid not null references users (id) on delete cascade,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null
);
create index sessions_user_idx on sessions (user_id);

create table otp_codes (
    id         bigserial primary key,
    email      text not null,
    code_hash  text not null,
    attempts   int not null default 0,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null,
    used_at    timestamptz
);
create index otp_codes_email_idx on otp_codes (email, created_at desc);

create table oauth_states (
    state      text primary key,
    verifier   text not null,
    redirect   text not null default '/',
    expires_at timestamptz not null
);

-- Maker–checker cho tỷ giá nhập tay (BR-19).
alter table provider_rates add column created_by uuid references users (id);
alter table provider_rates add column approved_by uuid references users (id);

-- Kênh thông báo đã liên kết (Telegram chat id, email).
create table notification_channels (
    id          uuid primary key default gen_random_uuid(),
    user_id     uuid not null references users (id) on delete cascade,
    kind        text not null check (kind in ('TELEGRAM', 'EMAIL')),
    address     text not null,
    status      text not null default 'CONNECTED' check (status in ('PENDING', 'CONNECTED', 'DISCONNECTED')),
    verified_at timestamptz,
    created_at  timestamptz not null default now(),
    unique (user_id, kind)
);

create table channel_link_tokens (
    token      text primary key,
    user_id    uuid not null references users (id) on delete cascade,
    kind       text not null,
    expires_at timestamptz not null
);

create table alerts (
    id                uuid primary key default gen_random_uuid(),
    user_id           uuid not null references users (id) on delete cascade,
    kind              text not null check (kind in ('MID_RATE_ABOVE', 'MID_RATE_BELOW', 'RECEIVE_AMOUNT_ABOVE', 'CHANGE_PCT_24H', 'TREND_VERY_GOOD')),
    pair              text not null,
    corridor_code     text not null references corridors (code),
    threshold         numeric(20,6),
    send_amount       numeric(20,6),
    channels          text[] not null default '{}',
    mode              text not null default 'RECURRING' check (mode in ('ONCE', 'RECURRING')),
    quiet_start       time,
    quiet_end         time,
    armed             boolean not null default true,
    status            text not null default 'ACTIVE' check (status in ('ACTIVE', 'PAUSED', 'COMPLETED')),
    last_triggered_at timestamptz,
    created_at        timestamptz not null default now()
);
create index alerts_pair_idx on alerts (pair, status, armed);

create table alert_events (
    id           bigserial primary key,
    alert_id     uuid not null references alerts (id) on delete cascade,
    triggered_at timestamptz not null default now(),
    snapshot     jsonb not null
);

-- Outbox thông báo (FR-NTF-004).
create table notifications (
    id              bigserial primary key,
    user_id         uuid not null references users (id) on delete cascade,
    kind            text not null check (kind in ('TELEGRAM', 'EMAIL')),
    address         text not null,
    subject         text not null default '',
    body            text not null,
    status          text not null default 'PENDING' check (status in ('PENDING', 'SENT', 'FAILED')),
    attempts        int not null default 0,
    next_attempt_at timestamptz not null default now(),
    sent_at         timestamptz,
    error           text,
    created_at      timestamptz not null default now()
);
create index notifications_pending_idx on notifications (next_attempt_at) where status = 'PENDING';

create table reminders (
    id                    uuid primary key default gen_random_uuid(),
    user_id               uuid not null references users (id) on delete cascade,
    corridor_code         text not null references corridors (code),
    payday                int not null check (payday between 1 and 31),
    amount                numeric(20,6) not null,
    window_days           int not null default 3 check (window_days between 0 and 7),
    send_hour_local       int not null default 19 check (send_hour_local between 0 and 23),
    channels              text[] not null default '{}',
    last_completed_period text,
    last_sent_on          date,
    status                text not null default 'ACTIVE' check (status in ('ACTIVE', 'PAUSED')),
    created_at            timestamptz not null default now()
);

create table recipient_links (
    id              uuid primary key default gen_random_uuid(),
    user_id         uuid not null references users (id) on delete cascade,
    token_hash      text not null unique,
    product_id      uuid not null references products (id),
    submitted_at    timestamptz not null,
    expected_vnd    numeric(20,6),
    show_amount     boolean not null default false,
    recipient_label text not null default '',
    expires_at      timestamptz not null,
    received_at     timestamptz,
    revoked_at      timestamptz,
    created_at      timestamptz not null default now()
);

create table guides (
    id          uuid primary key default gen_random_uuid(),
    slug        text not null unique,
    provider_id uuid references providers (id) on delete set null,
    country     text not null,
    title       text not null,
    summary     text not null default '',
    body_md     text not null,
    reviewed_at timestamptz not null default now(),
    status      text not null default 'PUBLISHED' check (status in ('DRAFT', 'PUBLISHED'))
);

create extension if not exists pg_trgm;
create table licensed_entities (
    id              uuid primary key default gen_random_uuid(),
    name            text not null,
    name_normalized text not null,
    country         text not null,
    regulator       text not null,
    license_no      text not null default '',
    source_url      text not null default ''
);
create index licensed_entities_trgm_idx on licensed_entities using gin (name_normalized gin_trgm_ops);
