#!/usr/bin/env node
// Sets up (or refreshes) the shared demo account of a QueryLab deployment:
//
//   1. a separate demo database with the sample company data, and a
//      read-only role with a random password (never printed or stored here);
//   2. the demo user, registered through the API, with one connection to
//      that database;
//   3. the `is_demo` flag on the user, which turns on the demo restrictions.
//      The API adds the example queries on the first demo sign-in.
//
// Safe to run again: it rotates the role's password and updates the
// connection. Requires `psql` on PATH and Node 20+.
//
// Secrets come from the environment or files, never from arguments:
//   DEMO_ADMIN_DATABASE_URL  owner role on the server that hosts the demo DB
//                            (needs CREATEDB and CREATEROLE)
//   METADATA_DATABASE_URL    QueryLab's metadata database (to set the flag)
//
// Example:
//   node scripts/demo/setup.mjs --api https://querylab.example.com \
//     --email demo@querylab.dev --password-file ../demo_password.txt

import { randomBytes } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const sampleDir = join(here, "..", "sample-db");

function args() {
  const out = {
    api: null,
    email: "demo@querylab.dev",
    name: "Demo",
    passwordFile: null,
    database: "querylab_demo",
    role: "querylab_demo_reader",
    connectionName: "Sample company (demo)",
    sslMode: "require",
    host: null,
  };
  const argv = process.argv.slice(2);
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i].replace(/^--/, "").replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    if (!(key in out)) throw new Error(`unknown option ${argv[i]}`);
    out[key] = argv[i + 1];
  }
  if (!out.api || !out.passwordFile) throw new Error("--api and --password-file are required");
  if (!/^[a-z_][a-z0-9_]*$/.test(out.database) || !/^[a-z_][a-z0-9_]*$/.test(out.role)) {
    throw new Error("--database and --role must be simple lowercase identifiers");
  }
  return out;
}

function requireEnv(name) {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set`);
  return value;
}

/** libpq environment for a URL, so secrets stay out of the process list. */
function pgEnv(url, database) {
  const u = new URL(url);
  const env = {
    ...process.env,
    PGHOST: u.hostname,
    PGPORT: u.port || "5432",
    PGUSER: decodeURIComponent(u.username),
    PGPASSWORD: decodeURIComponent(u.password),
    PGDATABASE: database ?? decodeURIComponent(u.pathname.slice(1)),
  };
  const ssl = u.searchParams.get("sslmode");
  if (ssl) env.PGSSLMODE = ssl;
  return env;
}

function psql(env, sql, { quiet = true } = {}) {
  const res = spawnSync("psql", ["-X", "-v", "ON_ERROR_STOP=1", "-At", ...(quiet ? ["-q"] : [])], {
    env,
    input: sql,
    encoding: "utf8",
  });
  if (res.status !== 0) throw new Error(`psql failed: ${res.stderr.trim()}`);
  return res.stdout.trim();
}

const quoteLiteral = (s) => `'${s.replace(/'/g, "''")}'`;

async function main() {
  const opts = args();
  const password = readFileSync(opts.passwordFile, "utf8").trim();
  if (password.length < 10) throw new Error("the demo password must have at least 10 characters");
  const adminUrl = requireEnv("DEMO_ADMIN_DATABASE_URL");
  const metadataUrl = requireEnv("METADATA_DATABASE_URL");
  const admin = pgEnv(adminUrl);
  const host = opts.host ?? new URL(adminUrl).hostname;
  const port = Number(new URL(adminUrl).port || 5432);

  // 1. Demo database and read-only role.
  const readerPassword = randomBytes(24).toString("base64url");
  const exists = psql(admin, `SELECT 1 FROM pg_database WHERE datname = ${quoteLiteral(opts.database)};`);
  if (!exists) {
    psql(admin, `CREATE DATABASE ${opts.database};`);
    console.log(`created database ${opts.database}`);
  }
  const roleExists = psql(admin, `SELECT 1 FROM pg_roles WHERE rolname = ${quoteLiteral(opts.role)};`);
  psql(
    admin,
    `${roleExists ? "ALTER" : "CREATE"} ROLE ${opts.role} LOGIN PASSWORD ${quoteLiteral(readerPassword)} CONNECTION LIMIT 20;
     ALTER ROLE ${opts.role} SET default_transaction_read_only = on;
     ALTER ROLE ${opts.role} SET statement_timeout = '15s';
     ALTER ROLE ${opts.role} SET idle_in_transaction_session_timeout = '30s';`,
  );
  console.log(`${roleExists ? "rotated the password of" : "created"} role ${opts.role}`);

  const demoDb = pgEnv(adminUrl, opts.database);
  const seeded = psql(demoDb, "SELECT 1 FROM pg_namespace WHERE nspname = 'sales';");
  if (!seeded) {
    for (const file of readdirSync(sampleDir).filter((f) => f.endsWith(".sql")).sort()) {
      const sql = readFileSync(join(sampleDir, file), "utf8")
        // The sample scripts create a local role with a well-known password;
        // the demo uses its own role instead.
        .split("\n")
        .filter((line) => !/^\s*(CREATE|ALTER) ROLE querylab_reader\b/.test(line))
        .join("\n")
        .replaceAll("querylab_reader", opts.role)
        .replaceAll("DATABASE sampledb", `DATABASE ${opts.database}`);
      psql(demoDb, sql);
      console.log(`loaded ${file}`);
    }
  }
  psql(
    demoDb,
    `GRANT CONNECT ON DATABASE ${opts.database} TO ${opts.role};
     GRANT USAGE ON SCHEMA public, sales, inventory, library TO ${opts.role};
     GRANT SELECT ON ALL TABLES IN SCHEMA public, sales, inventory, library TO ${opts.role};`,
  );

  // 2. Demo user and connection, through the API. The flag is cleared while
  //    the connection is changed (demo accounts cannot manage connections).
  const metadata = pgEnv(metadataUrl);
  psql(metadata, `UPDATE users SET is_demo = false WHERE lower(email) = lower(${quoteLiteral(opts.email)});`);

  const base = opts.api.replace(/\/+$/, "");
  let cookie = "";
  const call = async (method, path, body) => {
    const res = await fetch(`${base}${path}`, {
      method,
      headers: {
        "content-type": "application/json",
        "x-querylab-csrf": "1",
        ...(cookie ? { cookie } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
    });
    const setCookie = res.headers.get("set-cookie");
    if (setCookie) cookie = setCookie.split(";")[0];
    const text = await res.text();
    return { status: res.status, body: text ? JSON.parse(text) : null };
  };

  let login = await call("POST", "/api/auth/login", { email: opts.email, password });
  if (login.status === 401) {
    login = await call("POST", "/api/auth/register", { email: opts.email, password, display_name: opts.name });
    if (login.status !== 201) throw new Error(`register failed: ${login.status} ${JSON.stringify(login.body)}`);
    console.log(`registered ${opts.email}`);
  } else if (login.status !== 200) {
    throw new Error(`login failed: ${login.status} ${JSON.stringify(login.body)}`);
  }

  const connection = {
    name: opts.connectionName,
    host,
    port,
    database: opts.database,
    username: opts.role,
    password: readerPassword,
    ssl_mode: opts.sslMode,
    read_only: true,
    environment: "development",
  };
  const list = await call("GET", "/api/connections");
  const existing = (list.body ?? []).find((c) => c.name === opts.connectionName);
  const saved = existing
    ? await call("PUT", `/api/connections/${existing.id}`, connection)
    : await call("POST", "/api/connections", connection);
  if (saved.status !== 200 && saved.status !== 201) {
    throw new Error(`saving the connection failed: ${saved.status} ${JSON.stringify(saved.body)}`);
  }
  const test = await call("POST", `/api/connections/${saved.body.id}/test`);
  if (test.status !== 200 || test.body?.ok === false) {
    throw new Error(`the demo connection does not work: ${test.status} ${JSON.stringify(test.body)}`);
  }
  console.log(`connection "${opts.connectionName}" ${existing ? "updated" : "created"} and tested`);

  // 3. Turn on the demo restrictions.
  psql(metadata, `UPDATE users SET is_demo = true WHERE lower(email) = lower(${quoteLiteral(opts.email)});`);
  await call("POST", "/api/auth/logout");
  console.log(`${opts.email} is now the demo account (examples are added on the first demo sign-in)`);
}

main().catch((err) => {
  console.error(`demo setup failed: ${err.message}`);
  process.exit(1);
});
