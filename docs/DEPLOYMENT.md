# Deploying QueryLab

Production topology:

```
browser ──HTTPS──▶ Vercel (Next.js) ──/api/* rewrite, HTTPS──▶ Render or Railway (Rust API) ──TLS──▶ Neon (metadata PostgreSQL)
                                                                         └──TLS──▶ user target databases
```

The browser talks only to the Vercel origin. Vercel rewrites `/api/*` to
the API, so:

- the session cookie is first-party: `__Host-ql_session`, which is
  `HttpOnly`, `Secure` and `SameSite=Lax`
- the browser makes no cross-origin calls

The API is a single container image (`backend/Dockerfile`), which has these
properties:

- release build, running as a non-root user
- migrations embedded and applied on start
- `GET /health` for the platform health check

## 1. Metadata database (Neon)

1. Create a Neon project and a database, e.g. `querylab`.
2. Copy the connection string and keep `?sslmode=require`:
   `postgres://USER:PASSWORD@ep-xxx.region.aws.neon.tech/querylab?sslmode=require`
3. Migrations run automatically when the API starts (`RUN_MIGRATIONS=true`).
   The database role needs to be able to create tables in its database. The
   Neon owner role can.

> Use the **direct** endpoint, not the one ending in `-pooler`. The API
> keeps its own small connection pool and uses prepared statements, which
> transaction-mode poolers may not support. Keep `DATABASE_MAX_CONNECTIONS`
> below your plan's connection limit.

**With the Neon CLI:** the repository is linked through `neon.ts`. To set
it up:

1. Run `npm install` in the repository root.
2. Run `neon login`, then `neon deploy`.

`neon deploy` writes `DATABASE_URL` (the pooled URL) and
`DATABASE_URL_UNPOOLED` (the direct URL) into `.env.local`, which git
ignores. Use the **`DATABASE_URL_UNPOOLED`** value as the API's
`DATABASE_URL`.

The API logs `ignoring unrecognized connect parameter` for Neon's
`channel_binding=require`. This is harmless: the connection is still
TLS-only (`sslmode=require`) with SCRAM authentication.

Some corporate networks block outbound port 5432. If the API reports
`pool timed out` when started locally against Neon, use another network.
Hosted platforms are not affected.

## 2. Encryption key

Stored database passwords are encrypted with AES-256-GCM under this key.

```bash
openssl rand -base64 32
```

Store it in a secret manager **and back it up**. If the key is lost, every
saved connection must be re-entered. The development key in
`.env.example` is rejected when `APP_ENV=production`.

**Rotating the key:**

1. Generate a new key.
2. Set the new key as `ENCRYPTION_KEY` and give it a new `ENCRYPTION_KEY_ID`.
3. Move the old key to `ENCRYPTION_PREVIOUS_KEYS=1:<old base64>`.

Existing credentials stay readable. A connection is re-encrypted under the
new key when its password is updated. Keep the old key until every
connection has been updated.

## 3. API on Render

The repository includes a Blueprint (`render.yaml`).

1. Go to **New → Blueprint**, select the repository and apply it. This
   creates `querylab-api` from `backend/Dockerfile`, with `/health` as the
   health check.
2. Fill in the variables marked *sync: false*:
   - `DATABASE_URL`: the Neon URL
   - `ENCRYPTION_KEY`: from step 2
   - `CORS_ORIGINS`: your Vercel URL, e.g. `https://querylab.vercel.app`
3. Deploy and confirm the health check:
   `curl https://querylab-api.onrender.com/health`, which should return
   `{"status":"ok",...,"database":"ok"}`.

## 3b. API on Railway (alternative)

1. Create a new service from the repository and set **Root Directory** to
   `backend`.
2. Set **Config file path** to `/backend/railway.json`. This selects the
   Dockerfile builder, the `/health` health check and the restart policy.
3. Add the variables from the table below. Railway injects `PORT`, which
   the API reads.
4. Generate a public domain under **Settings → Networking**.

## 4. Frontend on Vercel

1. Import the repository and set **Root Directory** to `frontend`. The
   framework is detected as Next.js.
2. Add the environment variable `BACKEND_URL`, set to the API's public URL
   (e.g. `https://querylab-api.onrender.com`) **for the Production and
   Preview environments**. The `/api` rewrite is resolved at build time, so
   redeploy after changing it.
3. Deploy, then open the site. `https://<your-app>.vercel.app/api/health`
   should return the API health JSON through the rewrite.

## Production environment variables (API)

| Variable | Value | Notes |
| --- | --- | --- |
| `APP_ENV` | `production` | JSON logs, secure cookies, dev key rejected |
| `DATABASE_URL` | Neon URL with `sslmode=require` | required |
| `ENCRYPTION_KEY` / `ENCRYPTION_KEY_ID` | base64 key / `1` | required; back up |
| `CORS_ORIGINS` | `https://<your-app>.vercel.app` | only needed for direct browser calls; harmless otherwise |
| `COOKIE_SECURE` | `true` | the default in production; also enables HSTS |
| `TRUSTED_PROXY_HOPS` | `2` | Vercel rewrite + platform load balancer; see below |
| `ALLOW_PRIVATE_NETWORKS` | `false` | **must stay false** (SSRF protection) |
| `LOG_FORMAT` | `json` | the default in production |
| `RUST_LOG` | `querylab_api=info,tower_http=info,sqlx=warn` | |
| `DATABASE_MAX_CONNECTIONS` / `DATABASE_MIN_CONNECTIONS` | `10` / `2` | stay within the Neon plan's connection limit |
| `REQUEST_TIMEOUT_SECS`, `QUERY_*`, `*_RATE_LIMIT_*` | defaults | see the README configuration table |
| `IMPORT_MAX_BYTES` / `IMPORT_MEMORY_BUDGET_BYTES` | `52428800` / `157286400` | uploads are held in memory; keep the budget well below the instance's RAM |
| `MOCK_DATA_ALLOW_PRODUCTION` | `false` | leave unset: mock data is refused on production connections |
| `APP_BASE_URL` | `https://<your-app>.vercel.app` | used in password reset links |
| `EMAIL_PROVIDER` / `RESEND_API_KEY` / `EMAIL_FROM` | `resend` / key / sender | optional; without them password reset is off (`log` is refused in production) |
| `METRICS_TOKEN` | 16+ random characters | optional; enables `GET /metrics` on the API origin for Prometheus |
| `ERROR_WEBHOOK_URL` | e.g. a Slack incoming webhook | optional; receives ERROR events as JSON |
| `AUDIT_RETENTION_DAYS` | `365` | audit events older than this are purged daily (`0` keeps them) |
| `ASSISTANT_ENABLED` / `ASSISTANT_PROVIDER` / `ASSISTANT_TIER` | `false` / `gemini` / `free` | optional AI assistant; see [AI assistant](#ai-assistant) |
| `GEMINI_API_KEY` or `ANTHROPIC_API_KEY` | the provider's key | required only when the assistant is enabled |

**`TRUSTED_PROXY_HOPS`** decides which `X-Forwarded-For` entry counts as
the client address for rate limiting.

- Behind Vercel plus Render or Railway there are two proxies.
- After deploying, check the logs from a few failed logins. Rate limiting
  should key on real client addresses, not on a Vercel egress IP.
- If every client shows the same IP, increase the value by one.
- Never set it higher than the number of proxies you control. Otherwise
  clients can spoof their address.

## HTTPS and CORS

- Vercel, Render and Railway terminate TLS. The API sets `Secure`
  `__Host-` cookies and HSTS when `COOKIE_SECURE=true`.
- In production the browser only talks to Vercel. `CORS_ORIGINS` matters
  only if you call the API directly from another origin, and even then
  state-changing calls also need the `X-QueryLab-CSRF` header.

## Health checks and logging

- `GET /health` (also `/api/health`) returns `200` with
  `"database":"ok"`, or `503` with `"status":"degraded"` while the metadata
  database is unreachable. Both platforms restart or stop routing to
  unhealthy instances.
- Logs are JSON, one line per request, with these fields:
  - `method`, `path`, `status`, `latency_ms`
  - `request_id`, `user_id`
- Server errors and handler panics are logged at `ERROR`. Forward platform
  logs to your log tool, such as Render log streams or Railway log drains,
  and alert on `level=ERROR`.
- Users see the `request_id` as a "reference" in error messages.
- With `METRICS_TOKEN` set, scrape `https://<api-origin>/metrics` with
  `Authorization: Bearer <token>` (the route is not proxied by Vercel).
- With `ERROR_WEBHOOK_URL` set, ERROR events are also pushed to that URL
  (at most 30 per minute), so alerts do not depend on log forwarding.

## Demo account

A shared demo account lets anyone try QueryLab from the landing page. It
needs a database the API can reach from the internet (production blocks
private networks), kept separate from QueryLab's metadata.

1. Deploy a build that includes Phase 11 (it adds `users.is_demo`).
2. Put the demo password in a file outside the repository.
3. Run the setup script from the repository root, with an owner role of the
   server that will host the demo database (on Neon, the project's owner
   connection string) and the metadata database URL:

   ```bash
   export DEMO_ADMIN_DATABASE_URL='postgres://owner:…@host/neondb?sslmode=require'
   export METADATA_DATABASE_URL='postgres://owner:…@host/neondb?sslmode=require'
   node scripts/demo/setup.mjs --api https://<your-app> \
     --email demo@querylab.dev --password-file ../demo_password.txt
   ```

The script creates the `querylab_demo` database with the sample data and a
`querylab_demo_reader` role (random password, `SELECT` only, read-only
transactions, 15 s statement timeout, 20 connections), registers the demo
user, adds and tests its connection, and sets `is_demo`. Run it again to
rotate the role's password; it never prints secrets.

Notes:

- The demo database shares the server's compute with whatever else runs
  there; the role's limits keep visitors' queries small.
- To retire the demo: `UPDATE users SET is_demo = false WHERE …` (or delete
  the user), then drop the demo database and role.

## Admin console

Platform admins see `/admin`: usage numbers, accounts (with suspend and
reinstate) and workspaces. Grant the role to an existing account in the
metadata database:

```sql
UPDATE users SET is_platform_admin = true WHERE lower(email) = lower('you@example.com');
```

Remove it the same way with `false`. Admins cannot suspend themselves or
other admins from the console; to suspend an admin, remove the role first.

## Production smoke test

After every production deploy, check all of the following:

1. `GET /api/health` through the Vercel domain returns `200`.
2. Register a user. The response sets `__Host-ql_session` with `Secure`
   and `HttpOnly` (check in browser dev tools).
3. Add a connection to a **public** database and click **Test**. The test
   reports the server version.
4. Add a connection to `127.0.0.1` or `10.0.0.5`. It is rejected
   (SSRF protection).
5. Run `SELECT 1` and a `DELETE` on a read-only connection. The `DELETE`
   fails with `25006`.
6. Run Explain and Explain Analyze. The confirmation dialog appears and the
   plan renders.
7. Check that history, saved queries and the dashboard show the activity.
8. Log out. `/api/auth/me` returns `401`.

## Scaling notes

- Without `REDIS_URL`, rate limits, the per-user concurrency limit and the
  registry used to cancel running queries are held **in memory**, per
  instance. Run **one API instance** in that case; both blueprints pin
  replicas to 1.
- With `REDIS_URL` set (e.g. an Upstash `rediss://` URL), all four rate
  limiters, the concurrency limit and the execution registry live in Redis.
  The registry stores each query's backend pid, so any instance can cancel
  a query running on another. `GET /health` reports
  `"shared_state":"ok"` (or `"unavailable"`; `"disabled"` without Redis).
  `REDIS_PREFIX` (default `querylab`) separates several deployments sharing
  one Redis.
- If Redis is unreachable at startup the API logs an error and falls back
  to per-instance state. If it fails later, limits fail open (a local
  limiter takes over) so an outage never locks users out.
- Imports and mock data runs still keep their upload chunks and progress
  in the memory of the instance that started them (finished jobs are
  stored in `data_jobs`; jobs interrupted by a restart are marked failed).
  Before raising the instance count, make sure the platform routes a
  user's requests to one instance (sticky sessions), or uploads can land
  on an instance that does not have the job.
- Vertical scaling is straightforward. The metadata pool is small. Each
  query uses its own short-lived connection to the target database, so
  load on target databases tracks `MAX_CONCURRENT_QUERIES_PER_USER` × the
  number of active users.

## AI assistant

The assistant explains SQL and suggests fixes for failed statements. It uses
**Google Gemini** or **Anthropic**, chosen per deployment. It stays off until
two things are true:

1. The server enables it with a provider key.
2. A workspace admin turns it on under **Team Workspace → AI assistant**.

Each request sends the statement, the database error and the names and types
of the tables the statement mentions. It never sends query results. Sample
column values are sent only if both of these allow it: the server
(`ASSISTANT_SAMPLE_VALUES_ALLOWED`) and the workspace.

| Variable | Default | Notes |
| --- | --- | --- |
| `ASSISTANT_ENABLED` | `false` | the kill switch; with it off, `GET /api/auth/options` reports `assistant: false` |
| `ASSISTANT_PROVIDER` | `gemini` | `gemini` or `anthropic` |
| `GEMINI_API_KEY` / `ANTHROPIC_API_KEY` | — | the chosen provider's key; the API refuses to start without it while enabled |
| `ASSISTANT_TIER` | `free` | `free` is the Gemini free tier. Google may use free-tier prompts to improve its products. In production, free tier serves only the demo account unless `ASSISTANT_ALLOW_FREE_TIER_FOR_CUSTOMERS=true`. Use `paid` for real workspaces. |
| `ASSISTANT_MODEL`, `ASSISTANT_MODEL_<ACTION>` | `gemini-3.8-flash` / `claude-opus-5-5` | `<ACTION>` is `EXPLAIN`, `FIX`, `ASK` or `OPTIMIZE` |
| `ASSISTANT_EFFORT_<ACTION>` | `low` (explain), `medium` (fix, ask), `high` (optimize) | thinking depth per action |
| `ASSISTANT_RATE_LIMIT_PER_MINUTE` | `10` | per user |
| `ASSISTANT_MONTHLY_TOKENS` | `2000000` | per workspace; `0` means no limit |
| `ASSISTANT_DEMO_DAILY_REQUESTS` | `200` | for the whole demo account |
| `ASSISTANT_FALLBACK_MODEL` | `gemini-3.5-flash-lite` (Gemini), none (Anthropic) | answers when the main model is overloaded, rate limited or too slow; `none` turns it off |
| `ASSISTANT_TIMEOUT_SECS` | `45` | the whole request, schema lookup included; kept 5 s under `REQUEST_TIMEOUT_SECS`. With a fallback, the main model gets at most two thirds of it and the fallback at least 5 s |
| `ASSISTANT_MAX_OUTPUT_TOKENS` | `4096` | per provider call |
| `GEMINI_BASE_URL` / `GEMINI_API_VERSION` | Google's endpoint / `v1beta` | must be `https://` in production |
| `ANTHROPIC_BASE_URL` / `ANTHROPIC_FALLBACKS` | Anthropic's endpoint / `default` | `none` turns off the server-side fallback model used when a request is declined |

**Free tier in practice.** On the Gemini free tier the larger Flash models
are often overloaded: they return `503` or stop responding. With the
defaults, such a request waits up to about 30 s, then the fallback answers.
For the demo, set `ASSISTANT_MODEL=gemini-3.5-flash-lite`, which answered
Explain and Fix correctly in a few seconds in our checks. A paid key can use
`gemini-3.8-flash` as the main model.

When the API starts, it logs the provider, model, fallback, time limit and
tier, never the key. Each reply names the model that answered.
Usage is recorded per request in `assistant_usage`. Admins see the month's
tokens on the Team Workspace page. Each request also writes an
`assistant.requested` audit event, which contains no SQL.

Answers arrive as one JSON response, not a stream. Explain and Fix are
short, so a single response is enough; streaming comes with the Ask panel.

## Kubernetes (Helm)

The chart in `deploy/helm/querylab` runs the API and the web app as two
Deployments with Services. It also has an optional Ingress that serves `/`
from the web app and `/api` from the API on one host, which keeps the
session cookie first-party. CI lints and renders it for each provider.

1. Build and push the images:
   - `backend/Dockerfile` → `querylab-api`
   - `frontend/Dockerfile` → `querylab-web`. Without the Ingress, also pass
     `--build-arg BACKEND_URL=http://<release>-api:8080`, because Next.js
     fixes the `/api` rewrite at build time.
2. Create the Secrets. The chart never creates Secrets and never reads keys
   from values.

   ```bash
   kubectl create secret generic querylab \
     --from-literal=database-url='postgres://…?sslmode=require' \
     --from-literal=encryption-key="$(openssl rand -base64 32)"
   # Only when the assistant is enabled:
   kubectl create secret generic querylab-ai --from-file=gemini-api-key=./gemini.key
   ```

3. Install:

   ```bash
   helm install querylab deploy/helm/querylab \
     --set api.image.repository=<registry>/querylab-api \
     --set web.image.repository=<registry>/querylab-web \
     --set ingress.enabled=true --set ingress.host=querylab.example.com \
     --set api.appBaseUrl=https://querylab.example.com
   ```

The assistant's settings live under `assistant:` in `values.yaml`, and the
chart renders them as the variables above. For example, to use Anthropic on
a paid plan:

```yaml
assistant:
  enabled: true
  provider: anthropic
  tier: paid
  effort: { explain: low, fix: medium }
  anthropic:
    apiKey: { existingSecret: querylab-ai, key: anthropic-api-key }
```

The chart refuses these settings at install time:

- more than one API replica without `redis.urlSecret`;
- an unknown provider, action or effort;
- an enabled assistant without a key Secret.

With more than one replica, also route each user to one instance (sticky
sessions); see [Scaling notes](#scaling-notes).

## Running the production image locally

```bash
docker compose --profile full up --build   # API on :8080 + both databases
cd frontend && BACKEND_URL=http://127.0.0.1:8080 npm run build && npm start
```
