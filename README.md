# QueryLab

A browser-based SQL playground for PostgreSQL. Connect a database, write and run
SQL in a real editor, explore schemas, inspect execution plans and keep a history
of everything you ran — from a fast, dark-first developer UI.

| Layer    | Stack                                                                  |
| -------- | ---------------------------------------------------------------------- |
| Frontend | Next.js (App Router), TypeScript, Tailwind CSS, shadcn/ui, Monaco      |
| Backend  | Rust, Axum, Tokio, SQLx, Tower, Tracing                                 |
| Data     | PostgreSQL (application metadata), user-supplied PostgreSQL targets    |

## Repository layout

```
querylab/
├── frontend/          Next.js application (deploys to Vercel)
├── backend/           Rust Axum API (deploys to Railway / Render)
├── scripts/sample-db/ Seed data for the local sample target database
├── docs/              Deployment guide
├── PROJECT_PLAN.md    Product roadmap (10 phases, 3 releases)
├── render.yaml        Render Blueprint for the API
└── docker-compose.yml Local PostgreSQL services (+ API image with --profile full)
```

## Architecture

```
Browser ──► Next.js (Vercel) ──rewrite /api/*──► Rust API (Railway/Render)
                                                   │
                                                   ├──► Metadata PostgreSQL (users, connections, history)
                                                   ├──► Redis, optional (shared rate limits and running queries)
                                                   └──► User target databases (dedicated, short-lived connections)
```

- The browser only talks to the Next.js origin. `/api/*` is rewritten to the
  Rust API, so the session cookie is first-party and HttpOnly.
- The frontend and backend are deployed independently. Vercel serves the
  Next.js app only; the Rust server runs on a container platform.

## Live demo

The landing page offers **Try the live demo**: one click signs visitors in to
a shared, read-only demo account on a separate sample company database. The
same account also works with its email and password on the sign-in page.

- Demo accounts can explore, run read-only queries, save examples and build
  charts and dashboards (a "Sales overview" dashboard is included).
  Account, connection and workspace management are turned off.
- Visitors' history and saved items reset daily, and the example queries
  come back.
- Set one up (or refresh it) with `scripts/demo/setup.mjs`; see
  [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md#demo-account).

## API

Create a personal token in **Settings → API tokens** (scope `read`, `query`
or `write`) and send it as a bearer token; no CSRF header is needed:

```bash
curl -s https://<your-app>/api/query/execute \
  -H "Authorization: Bearer ql_pat_…" -H "Content-Type: application/json" \
  -d '{"connection_id": "<id>", "query": "select count(*) from sales.orders"}'
```

The API is described at `/api/openapi.json` (OpenAPI 3.1). Results can also
leave QueryLab as read-only **share links** and **scheduled** Slack or webhook
deliveries.

## Local development

### Prerequisites

- Node.js 20+ and npm
- Rust (stable) — `rustup` installs it
- PostgreSQL 15+ — via `docker compose` or a local install

### 1. Databases

```bash
docker compose up -d
```

This starts:

| Service       | Port | Purpose                                                  |
| ------------- | ---- | -------------------------------------------------------- |
| `metadata-db` | 5432 | QueryLab's own data                                      |
| `sample-db`   | 5433 | Demo target database with a read-only `querylab_reader`  |

### 2. Backend

```bash
cd backend
cp .env.example .env
cargo run
```

The API listens on `http://127.0.0.1:8080`. Check `GET /health`.

### 3. Frontend

```bash
cd frontend
cp .env.example .env.local
npm install
npm run dev
```

Open `http://localhost:3000`.

## Testing

```bash
# Backend: unit + offline API tests
cd backend && cargo test

# Backend: include database-backed tests. DATABASE_URL must point at a
# PostgreSQL 15+ server where the role can CREATE DATABASE (each test gets
# its own throwaway database).
DATABASE_URL=postgres://querylab:querylab@localhost:5432/querylab \
  cargo test -- --include-ignored

# Backend: multi-instance tests (shared limits, cross-instance cancel)
# also need Redis: docker compose --profile redis up -d
REDIS_URL=redis://127.0.0.1:6379 cargo test --test shared_state_api -- --include-ignored

# Frontend
cd frontend && npm run lint && npm run typecheck && npm test && npm run build

# Browser end-to-end (Playwright). Needs the API running with
# ALLOW_PRIVATE_NETWORKS=true; E2E_DATABASE_URL is the target database used.
cd frontend && npx playwright install chromium && npm run build && npm run e2e
```

## Backend architecture

```
src/
├── main.rs        binary entry: config, telemetry, migrations, server
├── lib.rs         library crate (router is constructible in tests)
├── config/        environment configuration
├── routes/        route table + cross-cutting middleware (CORS, tracing, limits)
├── handlers/      HTTP layer: extract/validate input, call services
├── services/      business logic (ownership, encryption, execution rules)
├── database/      pool, migrations and repositories (parameterised SQL only)
├── models/        DB records and API DTOs (+ validation)
├── errors/        AppError → consistent JSON error envelope
└── utils/         crypto (AES-256-GCM), validation helpers
```

**Error envelope** — every non-2xx response has the same shape:

```json
{ "error": { "code": "validation_error", "message": "request validation failed",
             "details": { "fields": [{ "field": "host", "message": "..." }] } } }
```

**Credential encryption** — connection passwords are encrypted with
AES-256-GCM using a random 96-bit nonce. The associated data binds each
ciphertext to its owner and connection id, so a ciphertext copied to another
row fails to decrypt. Keys carry an id, so `ENCRYPTION_PREVIOUS_KEYS` lets you
rotate keys without downtime.

## Authentication

- Passwords are hashed with **Argon2id** (hashing runs on a blocking thread).
- Sessions are opaque 256-bit random tokens. Only a SHA-256 digest is stored,
  so a database leak does not expose usable tokens. Sessions slide on
  activity (`SESSION_TTL_HOURS`) up to an absolute cap (`SESSION_MAX_AGE_DAYS`)
  and are revoked server-side on logout.
- The token is delivered as an `HttpOnly; SameSite=Lax` cookie (`Secure` and
  the `__Host-` prefix in production). API clients may instead send
  `Authorization: Bearer <token>`.
- **CSRF**: every state-changing `/api` request must carry `X-QueryLab-CSRF`.
  Browsers cannot attach custom headers cross-site without a CORS preflight,
  and preflights only succeed for `CORS_ORIGINS`.
- Login is rate-limited per IP and per account; unknown emails and wrong
  passwords produce identical responses and comparable timing.
- Every resource query is scoped by `user_id` in SQL; another user's ids return
  `404`, so ids cannot be probed.

The frontend's `proxy.ts` redirects visitors without a session cookie to
`/login`; the API remains the authority and a `401` anywhere sends the user
back to sign in.

**Account security** (Settings → Account security):

- **Password change** checks the current password and signs out every other
  session.
- **Sessions** lists the browsers signed in (device, address, last activity);
  any of them, or all others, can be signed out.
- **Two-factor authentication** (TOTP, RFC 6238, compatible with common
  authenticator apps):
  - Enrolment shows a QR code and the key. 2FA turns on once a code from it
    is verified, and ten one-time recovery codes are shown once.
  - The secret is encrypted like connection credentials (AES-256-GCM, bound
    to the user id). A used time step cannot be replayed.
  - A correct password then yields a five-minute challenge instead of a
    session; five wrong codes spend it.
  - Turning 2FA off needs the password and a code.
- **Password reset by email:**
  - Single-use links valid for one hour. A new request invalidates older
    links, and at most three are sent per hour.
  - The response is the same whether or not the account exists.
  - A reset signs out every session.
  - Email goes through a provider abstraction: Resend (`EMAIL_PROVIDER=resend`)
    in production, the log in development. Without a provider the feature is
    off and the login page hides the link.

## Team workspaces and permissions

Everyone has a **personal workspace**; **team workspaces** share connections,
connection groups, saved queries, folders and snippets. The sidebar switcher
chooses the workspace the app shows; **Team Workspace** (`/team`) manages
it.

- **Roles:**

  | Role | Can do |
  | --- | --- |
  | Viewer | Browse and run read-only statements, export, read saved queries and snippets |
  | Editor | Also run writes, apply changes, import, generate data, run migrations; create connections, queries, folders and snippets |
  | Admin | Also manage members, invitations and every connection |
  | Owner | Also manage owners and delete the workspace (a workspace keeps at least one owner) |

- **Connection access:** without a grant, access follows the role: viewers
  read, editors write, admins and owners manage. Per-connection grants
  (`none`, `read`, `write`, `admin`) adjust that for one member, for example
  to hide a production database from some editors. Viewers never get more
  than `read`, and whoever creates a connection manages it.
  - Writes need both the member's write access and a read-write connection.
    Members with read access always run inside `BEGIN READ ONLY`, even on a
    read-write connection.
  - Members use shared connections without ever seeing the credentials: no
    endpoint returns them. Credentials stay encrypted and bound to the
    connection's creator.
- **Invitations:** admins invite by email and role. The link works once,
  for 7 days, and only for an account with that email address. It is
  emailed when an email provider is configured, and can always be copied.
- **Isolation:** resources of a workspace the user is not a member of answer
  `404`, never `403`, so ids cannot be probed. Query history, saved plans,
  migration projects and data jobs stay personal, even on shared
  connections.
- **Snippets:** reusable SQL with `{{placeholders}}`. **Snippets** in the
  editor asks for each value and inserts the result at the cursor; a
  selection can be saved as a new snippet.
- **Audit:** role changes, membership changes, invitations and grant changes
  are audit events. Workspace admins see every event of their workspace in
  **Audit Logs**; others see their own.
- **Enforcement:** one authorization module (`services/authz.rs`) computes
  membership and effective access, and every connection, library, data and
  workspace endpoint goes through it. `tests/workspaces_api.rs` checks the
  permission matrix (role × grant × action) end to end.

## Connecting to user databases

Each operation against a user's database opens a **dedicated, short-lived
connection**. User SQL never runs on QueryLab's metadata pool.

- Options are built with `PgConnectOptions::new_without_pgpass()`, so the
  server's `PG*` environment variables and `.pgpass` never leak into a user
  connection.
- Statement logging is disabled for target connections, so user SQL and values
  never reach the logs.
- Read-only connections set `default_transaction_read_only=on` at startup.
  Use a role that only has `SELECT` grants for defence in depth (see
  `scripts/sample-db` for an example role).
- **SSRF protection**:
  - On save, loopback, private, link-local, CGNAT, ULA and metadata
    addresses, internal hostnames (`localhost`, `*.internal`, `*.local`, …)
    and ports below 1024 are rejected.
  - Right before connecting, the hostname is resolved and *every* address
    must be public.
  - `ALLOW_PRIVATE_NETWORKS=true` lifts the address rule for local
    development only.
  - DNS can change between the check and the connect, so production should
    also restrict egress at the network layer.
- Connection tests (`POST /api/connections/test` for unsaved drafts,
  `POST /api/connections/{id}/test` for saved ones) report the server
  version, role and read-only status. They warn when the role is a
  superuser, read-write mode is on, or TLS is not required.

**Connection manager:**

- **Environments:** each connection is tagged `development`, `staging` or
  `production`. Staging and production connections show a badge and a
  persistent banner while they are active.
- **Organizing:** connections can be filed into user-defined **groups**,
  by drag and drop or through the **Move to group** menu. They can also
  have a colour label, and can be searched and filtered by environment.
- **Status:**
  - Testing a saved connection records its status on the server:
    `online`, `unreachable`, `auth_failed`, `tls_error` or `error`, with the
    time, latency and error message.
  - **Reconnect** re-tests the connection and reloads its cached schema.
  - Changing the host, port, database, user, password or TLS settings
    clears the stale status.
- **TLS verification:** with `verify-ca` or `verify-full`, a custom CA
  bundle (PEM) can be supplied to verify the server, e.g. a provider's CA.
- **Duplicate** copies a connection. Its password is re-encrypted, because
  each ciphertext is bound to its connection id.

## SQL execution engine

`POST /api/query/execute` runs one statement on a dedicated connection:

1. Ownership is checked, credentials are decrypted, and the network policy is enforced.
2. `BEGIN READ ONLY` (read-only connections) or `BEGIN`, with
   `statement_timeout` set through `set_config()` (parameterised).
3. The statement is prepared with the **extended query protocol**. PostgreSQL
   accepts exactly one statement there, so `SELECT 1; COMMIT; DROP …` is
   rejected by the server instead of escaping the read-only transaction.
4. Rows are streamed up to the row limit and a ~32 MiB byte budget.
5. Read-only transactions are rolled back. Read-write transactions are
   committed after the statement has been fully drained, so a truncated
   `UPDATE … RETURNING` is never half-applied.
6. The connection is closed, so session state never leaks between runs.

Read-only enforcement relies on PostgreSQL itself — never on regex filtering
of SQL text. Use a role with only `SELECT` grants for defence in depth.

- **Cancellation**: clients send an `execution_id`.
  `POST /api/query/{execution_id}/cancel` issues `pg_cancel_backend` for the
  running backend; only its owner can cancel it.
- **Limits**: per-user rate limit, per-user concurrency limit, statement
  timeout (capped below the HTTP timeout), and a row and byte cap.
- **Values**: `numeric`, `money` and int8 values beyond 2^53 are returned as
  strings to preserve precision. `bytea` is returned as hex. Dates and
  timestamps (including `±infinity`), intervals, inet/cidr, json/jsonb, uuid
  and common arrays are decoded. Other types fall back to text.
- **Errors** carry SQLSTATE, position, detail and hint. The editor marks the
  reported position.
- `POST /api/query/explain` returns `EXPLAIN (FORMAT JSON)`.
  `analyze: true` additionally requires `confirm_analyze: true` and always
  runs inside a READ ONLY transaction that is rolled back, so ANALYZE cannot
  modify data even on read-write connections.

## SQL editor

- Monaco with custom dark and light themes, multiple persistent tabs,
  bracket matching, auto-indent, find/replace (`Ctrl+F` / `Ctrl+H`) and
  comment toggling (`Ctrl+/`).
- `Ctrl+Enter` runs the selection, or else the **statement under the
  cursor**. The splitter understands quotes, `E''` strings, dollar quoting
  and nested comments, and briefly highlights the executed range.
- Schema-aware autocomplete from `/catalog`:
  - tables (schema-qualified outside `public`), after `FROM`/`JOIN`
  - `schema.` → that schema's tables
  - `alias.` → columns with their types
  - keywords and common functions
- `Ctrl+S` saves, `Ctrl+Shift+F` formats (PostgreSQL dialect). A keyboard
  shortcut reference sits in the toolbar.

## Execution plans

- **Explain** shows the planner's estimates. **Explain Analyze…** (the menu
  next to Explain) shows the statement and asks for confirmation before
  running it. ANALYZE runs with `BUFFERS` inside a rolled-back read-only
  transaction. Data-modifying statements, including writable CTEs, fail with
  SQLSTATE 25006 and change nothing.
- The plan tree (`lib/plan.ts`, rendered by `components/results/plan-view.tsx`)
  shows, for every node:
  - its type, the relation and index it uses, and its join type
  - estimated → actual rows
  - its loop count
  - its **self** time (or self cost for plain EXPLAIN)
  - a bar showing its share of the total
- The time a node spends on its own excludes the time of its children.
  Inclusive time is time per loop multiplied by loops, except under
  `Gather`, where loops are workers running in parallel.
- **Hot spots:** nodes with at least 50% of the time are marked *hot*, and
  those with at least 20% are marked *warm*. The summary bar links to the
  slowest node and to the worst row estimate.
- **Warnings:**
  - row estimates off by 10× or more
  - sequential scans whose filter discards at least 90% of at least 1,000
    rows
  - sorts or hashes that spill to disk
  - temp-file writes
- Each node expands to show its conditions, sort and group keys, buffers,
  output columns and memory. The raw JSON plan is one click away and can be
  copied.
- **Save plan** keeps a plan for comparison in the Analyzer.

## Schema diff and migrations

- **Schema Diff** (`/schema-diff`) compares a source schema (the desired
  state) with a target schema, on the same or different connections, and
  lists every difference:
  - Covered: tables, columns (type, default, NOT NULL, identity,
    generated), constraints, indexes, views and materialized views,
    functions and procedures, triggers, enums, domains, sequences, and a
    missing target schema.
  - Objects are matched by name. A dropped and an added table with the same
    columns, or a dropped and an added column of the same type, are shown
    as possible renames.
  - Definitions come from PostgreSQL's own deparsers, with the schema's own
    qualifier removed so two schemas compare by content.
  - The script is ordered by dependency: drops first (triggers, views,
    functions, foreign keys, constraints, indexes, columns, tables,
    sequences, types), then creates and changes (schema, types, sequences,
    tables, columns, constraints, foreign keys, indexes, functions, views,
    triggers). It starts with `SET LOCAL search_path` and
    `check_function_bodies = off`.
  - Destructive changes (drops of tables, columns, types, sequences and
    materialized views, and narrowing type changes) are flagged and not
    selected by default. Each change shows the target and source
    definitions side by side, its SQL and, where possible, its undo SQL.
  - **Save as migration** stores the selected changes as a script, with the
    generated down script when wanted.
- **Migrations** (`/migrations`) are versioned scripts grouped in projects:
  - Scripts can be written by hand or saved from a diff. They can be edited
    until they have been applied somewhere, and may not contain
    `BEGIN`/`COMMIT`.
  - The status per connection comes from `querylab.schema_migrations` in
    the target database (project, version, name, checksum, applied at and
    by, duration). That table is created on the first apply.
  - **Apply** first does a dry run (the script runs and is rolled back),
    then asks for confirmation; production requires the connection name.
  - Scripts run in version order, in one transaction with the statement
    timeout, holding `pg_try_advisory_xact_lock`: a concurrent apply fails
    immediately instead of waiting. A failed script changes nothing and is
    reported with the PostgreSQL error.
  - A checksum mismatch on an applied version (the script was changed after
    it ran) blocks further applies.
  - **Roll back** runs the down script of the latest applied version.
  - Every run is recorded in the run history and in Query History as a
    *Migration*.
  - Read-only connections cannot apply.

## Performance and monitoring

- **Analyzer** (`/analyzer`):
  - **Query performance:** editor queries grouped by *fingerprint*: the
    statement with literals and parameters replaced by `?`, keywords
    lower-cased, comments and extra whitespace removed and value lists
    collapsed (`utils/fingerprint.rs`, a small tokenizer). Each group shows
    runs, failures, median, p95 and total time, with per-day timelines and
    the latest runs. History recorded before fingerprints existed is
    fingerprinted at startup.
  - **Plan comparison:** pick two saved plans to see time, cost and node
    count side by side, how each table is read (for example *Seq Scan →
    Bitmap Heap Scan*) and which operations appeared or disappeared, above
    both plan trees.
- **Monitoring** (`/monitoring`), for the active connection:
  - **Activity:** sessions of the database (`pg_stat_activity`) with state,
    running and transaction time, wait events, who they wait for and the
    statement.
  - **Locks:** a blocking tree from `pg_blocking_pids()` (who blocks whom,
    deadlocks included) and the locks those sessions hold or wait for.
  - **Sizes:** database, schema, table (table and index split, which add up
    to `pg_total_relation_size`) and index sizes, dead-tuple share, last
    vacuum and unused indexes.
  - **Top queries:** `pg_stat_statements` by total time, mean time or calls.
    When the extension is missing or unreadable the page says why.
  - Views refresh every 5, 10 or 30 seconds only while open; the server
    allows 30 refreshes a minute per user, connection and view. Each refresh
    uses a read-only connection with a 5 s statement timeout.
  - **Privileges:** without `pg_monitor` / `pg_read_all_stats`, other roles'
    statements are hidden by PostgreSQL; the page explains this instead of
    failing.
  - **Cancel and terminate** (`pg_cancel_backend`, `pg_terminate_backend`)
    need a read-write connection and the same typed confirmation as data
    changes on staging and production. PostgreSQL decides whether the role
    may signal the session. Every attempt that reaches the server is
    recorded in history as an *Admin action*.

## Library and workspace

- **History filters:** search, status, activity (editor queries or Data
  Studio changes), duration, date range and pinned. Filters combine, and
  pages stay correct because the keyset cursor applies after them.
- **Pins:** saved queries and history entries can be pinned. Pinned items
  are listed first, appear in the dashboard's **Pinned** panel and in
  **Ctrl+P**, a quick-open available on every page.
- **Folders and tags:**
  - Folders nest up to three levels. Moves are checked on the server
    inside a transaction that locks the user's folders, so a folder can
    never be moved into its own subtree, even by concurrent requests.
  - Names are unique among siblings.
  - Tags are lower-cased and trimmed: at most 20 per query and 40
    characters each. Filtering by several tags returns queries carrying
    all of them.
- **Tabs follow you:**
  - Open editor tabs (title, SQL, saved-query link), the active tab and
    the active connection are saved to the server shortly after each
    change and restored when you sign in elsewhere.
  - The newer side wins at sign-in. While several browsers are open the
    last write wins.
  - Local storage remains an offline cache, and tabs cached for another
    account in the same browser are never uploaded.
- **Retention:** history older than the account's retention setting
  (Settings, 90 days by default) is deleted hourly in batches. Pinned
  entries are kept.

## ER diagrams

**ER Diagrams** (`/diagrams`) draws a schema as tables and foreign keys.

- **Relationships** use crow's foot notation. A foreign key is one-to-one
  when a unique constraint or index (valid, not partial, no expressions)
  covers a subset of its columns, otherwise one-to-many. A nullable foreign
  key column makes the reference optional. Lines attach to the key columns.
- **Scope:** one schema at a time, optionally with views. Schemas with more
  than 150 tables open with the 150 most connected ones and a notice; the
  **Tables** picker shows any selection of up to 500. Foreign keys to tables
  that are not shown (other schemas or outside the selection) are counted,
  not drawn.
- **Layout:** automatic (ELK layered: referenced tables on the left) the
  first time; dragged positions are saved per connection and schema and
  restored on the next visit. **Reset layout** forgets them.
- **Navigation:** zoom, pan, minimap, **Find table** (highlights the table
  and its neighbours; Enter centres it), and clicking a table opens its
  columns, indexes, constraints and DDL in a side panel.
- **Export:** PNG, SVG, or PDF through the browser's print dialog, of the
  whole diagram, in the current theme or on a light background. Everything
  runs in the browser.

## Table Editor (Data Studio)

The **Table Editor** (`/tables`, or **Open in Data Studio** on a table in the
explorer) browses and edits table rows without writing SQL.

- **Browsing:**
  - Pages are fetched by the server: 50 to 1,000 rows per page.
  - Tables with a primary key (or a unique key whose columns are all
    NOT NULL) use keyset pagination when sorted by that key. Other sorts,
    and views, use offset pages with the key as a tiebreaker.
  - The first page reports the matching row count, counted up to 10,000
    and estimated beyond that.
  - Quick search matches any column as text; LIKE wildcards in the term are
    literal.
- **Filter builder:** column, operator and value rows combined with
  AND/OR groups, nested up to three levels. Operators:
  `= != > >= < <= like ilike in between is_null is_not_null`. The SQL
  shown under the builder is rendered by the server from the same model it
  executes.
- **Editing:**
  - Double-click a cell to edit it. Editors depend on the type: text,
    numbers, booleans and enums as lists, JSON in a larger box, with a NULL
    button for nullable columns.
  - **+ Row** adds a new row; columns left empty use their default.
  - The trash icon marks a row for deletion.
  - Generated columns, identity `ALWAYS` columns, arrays and `bytea` are
    read-only.
- **Applying:**
  - Changes are staged. **Review SQL** shows each generated statement, and
    **Apply** runs them in one transaction: deletes, then updates, then
    inserts.
  - Each update and delete must match exactly one row by its key, and
    every edited cell must still hold the value that was loaded.
    Otherwise everything is rolled back and the failing row is
    highlighted.
  - Editing requires a read-write connection, a row key and the matching
    table privilege.
  - Production connections require typing the connection name; staging
    connections ask for confirmation.
  - Every apply is recorded in query history with its statements.
- **Columns, copying and export:**
  - Hidden columns are remembered per table in the browser.
  - Ctrl+C copies the focused cell. Selected rows (or the page) copy as
    TSV or JSON.
  - **Export** streams CSV, JSON, Excel or SQL `INSERT` statements for all
    matching rows or for the selected rows, with the visible columns (see
    [Import, export and mock data](#import-export-and-mock-data)).
  - CSV text that a spreadsheet would run as a formula is prefixed with
    `'`.

**How values stay safe** (`backend/src/services/sql_builder.rs`):

- Column names are checked against the live catalog and quoted.
- Every value is bound as a text parameter and cast to the column's
  catalog type, e.g. `CAST($1 AS integer)`. PostgreSQL's own input
  functions parse it.
- Rows are read as text, so keys, cursors and the stale-value check
  compare exactly what was loaded.

## Import, export and mock data

**Import / Export** (`/data`) loads files into tables, generates test data
and lists past jobs.

- **Imports** (CSV with any delimiter; JSON as an array of objects or one
  object per line; up to 50 MiB):
  - The browser uploads the file in 4 MiB chunks, so no proxy body limit
    applies. A retried chunk is acknowledged and an out-of-order chunk is
    answered with the offset to resume from. The file is held in memory only
    while the import exists, against a server-wide memory budget, and is
    never stored.
  - **Analyze** detects the format, delimiter and header, counts the rows,
    reports unreadable rows with their line numbers and infers a type for
    each column from the first 1,000 rows.
  - **Mapping** matches file columns to table columns by name (ignoring
    case and punctuation). The check flags required columns that are not
    mapped, generated columns, values that do not fit the column's type or
    length, and identity or sequence columns that receive file values.
  - **Duplicates:** report them as errors, skip them
    (`ON CONFLICT DO NOTHING`) or update the existing rows
    (`ON CONFLICT (key) DO UPDATE`) on a chosen primary key or unique index.
  - **Invalid rows:** *all or nothing* rolls back on the first invalid row;
    *skip invalid* writes the valid rows and reports the others.
  - **How it runs:** in one transaction on the target, rows are streamed
    with `COPY … FROM STDIN` into a temporary staging table. On PostgreSQL
    16+ every value is checked with `pg_input_is_valid`, so type errors are
    found in one pass. Rows are then merged in batches of 5,000, each under a
    savepoint. A failing batch is split in halves until the failing rows are
    isolated, so unique, foreign key and check violations are also reported
    per row with their line number.
  - Imports need a read-write connection and INSERT (and, for updates,
    UPDATE) privilege; production connections require typing the
    connection name. Progress is polled; a running import can be cancelled.
- **Exports** stream with flat memory: rows are read from a cursor inside
  `BEGIN READ ONLY` and encoded on the fly.
  - Sources: a whole table, the rows matching a Table Editor filter, the
    selected rows, or the full result of one read-only statement (**Export
    all** in the results panel).
  - Formats: CSV, JSON, SQL `INSERT` statements (up to 1,000,000 rows) and
    Excel `.xlsx` (up to 200,000 rows, built in constant memory).
  - Statement results are read as PostgreSQL text (the statement is wrapped
    as a subquery), so arrays, ranges and other types match a table export.
    Statements that cannot be wrapped, such as `SHOW`, fall back to decoded
    values.
- **Mock data:**
  - Choose tables and row counts (up to 100,000 per table, 1,000,000 per
    run). Tables are filled in foreign key order. **Add to the run** adds
    parents that have no rows.
  - Each column gets a generator from its name and type: names, emails,
    companies, products, addresses, countries, phone numbers, URLs, text,
    numbers, dates, timestamps, UUIDs, JSON, enum labels and more. Any
    generator can be changed per column.
  - Foreign keys draw from rows generated for another table of the run, or
    from existing rows. Self-references point at rows written earlier in the
    run. Cycles between tables are refused with an explanation.
  - CHECK constraints such as `x > 0`, `x BETWEEN 1 AND 5` and
    `status IN (…)` narrow the generators; other checks are listed as
    warnings. Unique text values get a per-run suffix and unique integers
    become sequences after the current maximum. Rows that still collide
    are skipped and counted.
  - The same seed produces the same values; the preview shows sample rows.
  - Runs are refused on production connections unless
    `MOCK_DATA_ALLOW_PRODUCTION=true`, and write everything in one
    transaction.
- **Jobs:** every import, export and mock data run is recorded in
  `data_jobs` with its counts and report; imports and mock data runs also
  appear in query history.

## Security and operations

- **Response hardening:** every response carries the following headers.
  `Strict-Transport-Security` is added when `COOKIE_SECURE` is on (HTTPS).
  - `X-Content-Type-Options: nosniff`
  - `X-Frame-Options: DENY`
  - `Referrer-Policy: no-referrer`
  - a deny-all `Content-Security-Policy`
  - `Cache-Control: no-store`
- **Request limits:**
  - Bodies over 2 MiB get `413 payload_too_large`.
  - SQL is capped at 1 MiB.
  - Row limits and timeouts requested by clients are clamped to the server
    maximums.
  - Executions are limited per minute and per user, and so are concurrent
    executions. The concurrency limit returns `429` with `Retry-After`.
- **Structured logs:** set `LOG_FORMAT=json`; this is the default in
  production. Each request produces one line with:
  - method and path (never the query string or body)
  - status and `latency_ms`
  - `request_id` and `user_id`

  5xx responses log at `error` level, so alert on `level=ERROR`.
- **Error monitoring:**
  - A handler panic becomes a JSON `500 internal_error` instead of a
    dropped connection, and the panic message is logged.
  - Internal error details are logged, never returned.
  - Every response has an `X-Request-Id`. The UI shows it as a "reference"
    on server errors, so a user report maps to one log line.
- **Pool tuning:**
  - The metadata pool keeps `DATABASE_MIN_CONNECTIONS` warm and recycles
    connections after `DATABASE_MAX_LIFETIME_SECS`, which picks up
    failovers.
  - Target databases are never pooled. Each execution opens and closes its
    own connection, so sessions and credentials of different users cannot
    mix.
- **Audit log** (`/audit`, `audit_events`):
  - Records sign-ins (including failures), account changes, connection
    changes, every executed statement and EXPLAIN ANALYZE, and every
    privileged action: Data Studio applies, imports, mock data, exports,
    migrations, and cancelling or terminating database sessions.
  - Each event has the actor, the client address and the request id.
    Executed SQL is truncated to 10 KB; bound parameters are never stored.
  - The table is append-only: a trigger rejects updates and deletes (and
    `TRUNCATE`), and the application role has no `UPDATE` or `TRUNCATE`
    privilege. Only events older than `AUDIT_RETENTION_DAYS` (365 by
    default) can be purged, by the daily retention job.
  - The page filters by action, connection and date, and exports CSV.
- **Metrics:** `GET /metrics` serves Prometheus text when `METRICS_TOKEN` is
  set; scrapers send it as a bearer token. Without the token setting it
  returns 404. It includes:
  - request counts by method and status class, and a latency histogram;
  - running executions, active data jobs and reserved upload memory;
  - metadata pool size, uptime and build info.
- **Error tracking:** with `ERROR_WEBHOOK_URL` set, every ERROR-level event
  (5xx responses, panics, failed background work) is posted as JSON with
  its request id, at most 30 per minute. The payload includes a `text`
  field, so Slack incoming webhooks work as is.
- **Tests:**
  - `backend/tests/security_api.rs` covers forged and tampered tokens,
    session independence, racing registrations, payload validation, and
    cross-user access to every connection endpoint.
  - It also checks that credentials never appear in responses, and that the
    concurrency and rate limits hold under parallel requests.
  - Frontend component tests run with Testing Library in jsdom.

## Configuration (backend)

| Variable                   | Default                  | Description |
| -------------------------- | ------------------------ | ----------- |
| `DATABASE_URL`             | —                        | Metadata database (required) |
| `ENCRYPTION_KEY`           | —                        | Base64 32-byte key (required; dev key rejected in production) |
| `ENCRYPTION_KEY_ID`        | `1`                      | Id stamped on new ciphertexts |
| `ENCRYPTION_PREVIOUS_KEYS` | —                        | `id:base64,...` keys accepted for decryption |
| `RUN_MIGRATIONS`           | `true`                   | Apply migrations on startup |
| `DATABASE_MAX_CONNECTIONS` / `DATABASE_MIN_CONNECTIONS` | `10` / `2` | Metadata pool size (min kept warm) |
| `DATABASE_ACQUIRE_TIMEOUT_SECS` | `10`                | Wait for a free pool connection before failing |
| `DATABASE_IDLE_TIMEOUT_SECS` / `DATABASE_MAX_LIFETIME_SECS` | `300` / `1800` | Close idle / recycle old metadata connections |
| `APP_ENV`                  | `development`            | `production` enables JSON logs and strict checks |
| `HOST` / `PORT`            | `0.0.0.0` / `8080`       | Bind address |
| `CORS_ORIGINS`             | `http://localhost:3000`  | Comma-separated origins for direct API access |
| `LOG_FORMAT`               | `pretty` (dev)           | `pretty` or `json` |
| `REQUEST_TIMEOUT_SECS`     | `120`                    | Hard per-request timeout |
| `SESSION_TTL_HOURS`        | `168`                    | Sliding session lifetime |
| `SESSION_MAX_AGE_DAYS`     | `30`                     | Absolute session lifetime |
| `COOKIE_SECURE`            | `true` in production     | `Secure` + `__Host-` session cookie |
| `TRUSTED_PROXY_HOPS`       | `0`                      | Reverse proxies whose `X-Forwarded-For` entry is trusted |
| `AUTH_RATE_LIMIT_PER_MINUTE` | `10`                   | Login/registration attempts per IP and per account |
| `ALLOW_PRIVATE_NETWORKS`   | `false`                  | Allow target DBs on private/loopback networks (dev only) |
| `TARGET_CONNECT_TIMEOUT_SECS` | `10`                  | Connect timeout for target databases |
| `TARGET_CONNECT_RATE_LIMIT_PER_MINUTE` | `60`         | Target connections per user per minute |
| `QUERY_TIMEOUT_SECS`       | `30`                     | Default statement timeout |
| `QUERY_MAX_TIMEOUT_SECS`   | `300`                    | Max timeout a client may request (capped below `REQUEST_TIMEOUT_SECS`) |
| `QUERY_DEFAULT_MAX_ROWS`   | `1000`                   | Default row limit |
| `QUERY_MAX_ROWS`           | `10000`                  | Hard row limit |
| `QUERY_RATE_LIMIT_PER_MINUTE` | `120`                 | Executions per user per minute |
| `MAX_CONCURRENT_QUERIES_PER_USER` | `3`               | Simultaneous executions per user |
| `IMPORT_MAX_BYTES`         | `52428800` (50 MiB)      | Largest file an import accepts |
| `IMPORT_MEMORY_BUDGET_BYTES` | 3 × `IMPORT_MAX_BYTES` | Upload bytes held in memory across all imports |
| `MOCK_DATA_ALLOW_PRODUCTION` | `false`                | Allow mock data on production connections |
| `APP_BASE_URL`             | `http://localhost:3000`  | Public web app URL used in emailed links |
| `EMAIL_PROVIDER`           | `log` (dev), off (prod)  | `resend`, `log` (development only) or `none` |
| `RESEND_API_KEY` / `EMAIL_FROM` | —                   | Required with `EMAIL_PROVIDER=resend` |
| `METRICS_TOKEN`            | —                        | Enables `GET /metrics` for this bearer token (16+ characters) |
| `ERROR_WEBHOOK_URL`        | —                        | ERROR events are posted here as JSON |
| `AUDIT_RETENTION_DAYS`     | `365`                    | Audit events older than this are purged (`0` keeps them) |
| `ASSISTANT_ENABLED`        | `false`                  | AI SQL assistant; needs `GEMINI_API_KEY` or `ANTHROPIC_API_KEY`. All `ASSISTANT_*` settings: [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md#ai-assistant) |

## API

| Method | Path           | Description                                        |
| ------ | -------------- | -------------------------------------------------- |
| GET    | `/health`      | Liveness + metadata DB readiness (503 if degraded) |
| GET    | `/api/health`  | Same, reachable through the frontend proxy         |
| GET    | `/api/version` | Build and API version                              |
| POST   | `/api/auth/register` | Create an account and start a session        |
| POST   | `/api/auth/login`    | Start a session                              |
| POST   | `/api/auth/logout`   | Revoke the current session                   |
| GET    | `/api/auth/me`       | Current user                                 |
| GET    | `/api/auth/options`  | Optional features (`password_reset`)         |
| POST   | `/api/auth/login/2fa` | `{challenge, code}` → session (accounts with 2FA) |
| GET    | `/api/auth/security` | 2FA status and recovery codes left           |
| POST   | `/api/auth/password` | `{current_password, new_password}`; signs out other sessions |
| GET/DELETE | `/api/auth/sessions` | List sessions / sign out all others      |
| DELETE | `/api/auth/sessions/{id}` | Sign out one session                    |
| POST   | `/api/auth/2fa/enroll` | New secret, `otpauth://` URI and QR SVG    |
| POST   | `/api/auth/2fa/verify` | `{code}` → turns 2FA on, returns recovery codes |
| POST   | `/api/auth/2fa/recovery-codes` | `{code}` → new recovery codes      |
| POST   | `/api/auth/2fa/disable` | `{password, code}`                        |
| POST   | `/api/auth/password-reset` | `{email}` → `202` (emails a link if the account exists) |
| GET    | `/api/auth/password-reset?token=` | Whether a reset link is valid    |
| POST   | `/api/auth/password-reset/confirm` | `{token, new_password}`; signs out every session |
| GET/POST | `/api/workspaces` | List the user's workspaces (personal first) / create a team workspace |
| GET/PUT/DELETE | `/api/workspaces/{id}` | Workspace (any member) / rename (admin) / delete (owner, not personal) |
| GET    | `/api/workspaces/{id}/members` | Members and roles |
| PUT/DELETE | `/api/workspaces/{id}/members/{user_id}` | Change a role (`{role}`) / remove a member or leave |
| GET/POST | `/api/workspaces/{id}/invitations` | Pending invitations / invite `{email, role}` → `{invitation, link, emailed}` |
| DELETE | `/api/workspaces/{id}/invitations/{invitation_id}` | Revoke an invitation |
| GET/POST | `/api/invitations/{token}[/accept]` | Preview / accept (signed in with the invited email) |
| GET    | `/api/connections/{id}/grants` | Members with their grant and effective access (connection admins) |
| PUT    | `/api/connections/{id}/grants/{user_id}` | `{access: none\|read\|write\|admin\|null}` (`null` = role default) |
| GET/POST | `/api/snippets?workspace_id=` | List / create snippets `{workspace_id?, name, description?, body, tags}` |
| GET/PUT/DELETE | `/api/snippets/{id}` | One snippet (editors and above change it) |
| GET    | `/api/audit-events?action=&actor=&connection_id=&from=&to=&before=&limit=` | Audit events (keyset paginated; `action` ending in `.` matches a prefix) |
| GET    | `/api/audit-events/export?…` | Same filters as CSV (up to 50,000 rows) |
| GET    | `/metrics`           | Prometheus metrics (`Authorization: Bearer $METRICS_TOKEN`) |
| GET    | `/api/connections?workspace_id=` | Connections the user can see, with their `access` (no secrets) |
| POST   | `/api/connections`        | Create a connection in `workspace_id` (default personal; password encrypted) |
| GET    | `/api/connections/{id}`   | Get a connection                         |
| PUT    | `/api/connections/{id}`   | Update; omit `password` to keep it       |
| DELETE | `/api/connections/{id}`   | Delete a connection                      |
| POST   | `/api/connections/test`   | Test an unsaved connection               |
| POST   | `/api/connections/{id}/test` | Test a saved connection and record its status |
| POST   | `/api/connections/{id}/duplicate` | Copy a connection (credentials re-encrypted) |
| GET, POST | `/api/connection-groups` | List or create connection groups         |
| PUT, DELETE | `/api/connection-groups/{id}` | Rename/reorder or delete a group (connections become ungrouped) |
| GET    | `/api/connections/{id}/schemas` | Schemas with table counts          |
| GET    | `/api/connections/{id}/tables?schema=` | Tables, views, row estimates, sizes |
| GET    | `/api/connections/{id}/tables/{table}/columns?schema=` | Columns, types, PK/FK |
| GET    | `/api/connections/{id}/tables/{table}/indexes?schema=` | Index definitions   |
| GET    | `/api/connections/{id}/tables/{table}/relationships?schema=` | Incoming/outgoing FKs |
| GET    | `/api/connections/{id}/catalog` | All tables + columns (autocomplete) |
| GET    | `/api/connections/{id}/tables/{table}/constraints?schema=` | PK, FK, unique, check, exclusion with definitions |
| GET    | `/api/connections/{id}/tables/{table}/ddl?schema=` | Generated CREATE TABLE / VIEW (+ indexes, triggers, comments) |
| GET    | `/api/connections/{id}/functions?schema=` | Functions and procedures (extension-owned hidden) |
| GET    | `/api/connections/{id}/functions/{oid}` | Function detail with `CREATE OR REPLACE` definition |
| GET    | `/api/connections/{id}/triggers?schema=&table=` | Triggers with timing, events and definition |
| GET    | `/api/connections/{id}/objects?schema=` | Sequences and user-defined types |
| GET    | `/api/connections/{id}/search?q=` | Search tables, columns and functions |
| GET    | `/api/connections/{id}/schema-graph?schema=&tables=&include_views=&limit=` | Tables, keys and foreign keys with inferred cardinality |
| GET/PUT/DELETE | `/api/connections/{id}/diagram-layouts/{schema}` | Saved diagram positions (`DELETE` resets the layout) |
| POST   | `/api/connections/{id}/data/browse` | One page of rows: `{schema, table, filter, sort, search, page_size, cursor}` |
| POST   | `/api/connections/{id}/data/preview` | SQL for a filter and/or change set, without running it |
| POST   | `/api/connections/{id}/data/apply` | Apply a change set in one transaction: `{schema, table, changes, confirm}` |
| POST   | `/api/connections/{id}/data/export` | Stream rows as CSV, JSON, Excel or SQL `INSERT` statements |
| POST   | `/api/connections/{id}/exports` | `{format, source: {type: "table", schema, table, filter?, sort?, search?, keys?, columns?} \| {type: "query", sql, name?}}` → streamed file |
| POST   | `/api/connections/{id}/imports` | `{file_name, size}` → `{import_id, max_chunk_bytes}` |
| PUT    | `/api/imports/{id}/data?offset=` | Upload one chunk (raw bytes) |
| POST   | `/api/imports/{id}/analyze` | `{format?, delimiter?, has_header?}` → columns, inferred types, preview rows, unreadable rows |
| POST   | `/api/imports/{id}/check` | `{schema, table, mapping?}` → target columns, suggested or checked mapping, issues, unique keys |
| POST   | `/api/imports/{id}/run` | `{schema, table, mapping, duplicate_mode, conflict_columns?, error_mode, empty_as_null, confirm?}` → job |
| GET/DELETE | `/api/imports/{id}` | Progress and report / cancel or discard |
| POST   | `/api/connections/{id}/mock-data/preview` | `{tables: [{schema, table, rows, columns?}], seed?}` → fill order, generators, sample rows |
| POST   | `/api/connections/{id}/mock-data/run` | Same body plus `confirm`; refused on production → job |
| GET    | `/api/data-jobs?kind=&limit=` | Recent imports, exports and mock data runs |
| GET    | `/api/data-jobs/{id}` | Live progress or stored report |
| POST   | `/api/data-jobs/{id}/cancel` | Cancel a running job |
| POST   | `/api/query/execute`      | Execute one SQL statement                |
| POST   | `/api/query/explain`      | EXPLAIN / EXPLAIN ANALYZE (JSON plan)    |
| POST   | `/api/query/{execution_id}/cancel` | Cancel a running execution      |
| POST   | `/api/assistant/explain`  | Explain a statement (AI assistant)       |
| POST   | `/api/assistant/fix`      | Suggest a fix for a failed statement (`{connection_id, sql, error}`) |
| GET    | `/api/assistant/usage?workspace_id=` | Assistant tokens and requests this month |
| GET/PUT | `/api/workspaces/{id}/assistant` | Workspace assistant settings (PUT: admins) |
| GET    | `/api/history?limit=&before=&status=&kind=&connection_id=&q=&min_ms=&max_ms=&from=&to=&pinned=` | Execution history (keyset paginated, combinable filters) |
| PUT    | `/api/history/{id}/pin`   | Pin or unpin an entry (`{pinned}`)       |
| GET    | `/api/history/{id}`       | One history entry                        |
| DELETE | `/api/history/{id}`       | Delete one entry                         |
| DELETE | `/api/history`            | Clear history                            |
| GET    | `/api/queries?q=&collection_id=&tags=&pinned=` | List/search saved queries (pinned first; `tags` must all match) |
| PUT    | `/api/queries/{id}/pin`   | Pin or unpin a saved query               |
| GET    | `/api/tags`               | The user's tags with counts              |
| POST   | `/api/queries`            | Save a query                             |
| GET    | `/api/queries/{id}`       | Get a saved query                        |
| PUT    | `/api/queries/{id}`       | Update (explicit `null` clears a link)   |
| DELETE | `/api/queries/{id}`       | Delete a saved query                     |
| GET/POST | `/api/collections`      | List/create folders (`parent_id` nests them) |
| PUT/DELETE | `/api/collections/{id}` | Rename and/or move (`parent_id`); delete removes subfolders, queries are kept |
| GET    | `/api/stats?days=`        | Dashboard statistics                     |
| GET    | `/api/performance/fingerprints?connection_id=&days=` | Editor queries grouped by fingerprint (fingerprints are strings) |
| GET    | `/api/performance/fingerprints/{fingerprint}?connection_id=&days=` | Daily p50/p95 and recent runs of one fingerprint |
| GET/POST | `/api/plans`            | List/save plans (`{name, connection_id, sql, plan}`, at most 500) |
| GET/DELETE | `/api/plans/{id}`     | One saved plan with its EXPLAIN result   |
| POST   | `/api/schema-diff`        | `{source:{connection_id,schema}, target:{…}}` → ordered changes with SQL, undo SQL and rename hints |
| GET/POST | `/api/migration-projects` | List/create migration projects       |
| DELETE | `/api/migration-projects/{id}` | Delete a project and its scripts (databases keep their applied state) |
| GET/POST | `/api/migration-projects/{id}/migrations` | List/create scripts (`{version?, name, up_sql, down_sql?}`) |
| GET    | `/api/migration-projects/{id}/status?connection_id=` | Applied, pending and drifted scripts on a database |
| GET/PUT/DELETE | `/api/migrations/{id}` | One script; edit or delete only while not applied |
| POST   | `/api/migrations/{id}/apply` | `{connection_id, confirm?, dry_run?}` |
| POST   | `/api/migrations/{id}/rollback` | Runs the down script of the latest applied version |
| GET    | `/api/migration-runs?project_id=&connection_id=` | Run history |
| GET    | `/api/connections/{id}/monitor/activity` | Sessions and the role's monitoring privileges |
| GET    | `/api/connections/{id}/monitor/locks` | Blocking tree and related locks |
| GET    | `/api/connections/{id}/monitor/sizes?schema=` | Database, schema, table and index sizes |
| GET    | `/api/connections/{id}/monitor/top-queries?sort=total\|mean\|calls` | `pg_stat_statements` (`available: false` with a reason when not readable) |
| POST   | `/api/connections/{id}/monitor/backends/{pid}/cancel` | Cancel a session's statement (`{confirm}`) |
| POST   | `/api/connections/{id}/monitor/backends/{pid}/terminate` | Terminate a session (`{confirm}`) |
| GET/PUT | `/api/workspace/tabs`    | Load/save the synced editor session (≤ 50 tabs, ≤ 2 MiB) |
| GET/PUT | `/api/workspace/settings` | History retention in days (1–3650, default 90) |

Every execution is recorded in history with status (`success`, `error`,
`timeout`, `cancelled`), duration, row count and error message. Saved queries
and history reference connections and collections through composite foreign
keys `(id, user_id)`, so a user can never attach another user's resources.
Deleting a connection or collection unlinks rather than deletes queries.

Schema metadata is read from `pg_catalog` with fully parameterised queries
(exact schema/table names, no identifier quoting or string building) on a
read-only connection with a statement timeout. `?schema=` defaults to `public`.

All endpoints except health, version, register and login require a session.

## Roadmap

[PROJECT_PLAN.md](PROJECT_PLAN.md) describes the next stage of the
platform. Each phase lists:

- what already exists and what remains
- frontend and backend tasks
- API endpoints
- metadata schema changes
- dependencies on other phases
- acceptance criteria and tests

Phases are implemented one at a time, after their plan is reviewed.

## Deployment

The guide is in [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md). It covers:

- the frontend on **Vercel**
- the API on **Render** (`render.yaml`) or **Railway**
  (`backend/railway.json`), both building `backend/Dockerfile`
- the metadata database on **Neon**
- production environment variables, HTTPS and CORS, health checks,
  logging, key rotation and a smoke-test checklist

CI builds the production image on every pull request and smoke-tests it.

## License

MIT
