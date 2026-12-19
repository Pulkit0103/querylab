//! Shared demo accounts.
//!
//! Anyone may use a demo account, so it is limited by an allow-list: reads
//! (`GET`) plus running queries and saving examples. Everything else —
//! account security, connections, workspaces, writes to the target database
//! — is refused with `demo_account`, including routes added later. A few
//! reads are refused too, because they would show one visitor's details to
//! another (sessions and the audit log).
//!
//! A periodic job removes what visitors created more than a day ago and puts
//! the example queries back, so every visitor starts from a tidy account.

use std::time::Duration;

use axum::http::Method;
use uuid::Uuid;

use crate::{
    database::{demo as repo, library, users},
    errors::AppResult,
    state::AppState,
};

/// Visitors' history and saved items are kept this long.
pub const RETENTION_HOURS: i32 = 24;

/// Changes a demo account may make (method, route below `/api`).
const ALLOWED_WRITES: &[(&str, &str)] = &[
    ("POST", "/auth/logout"),
    ("POST", "/query/execute"),
    ("POST", "/query/explain"),
    ("POST", "/query/{execution_id}/cancel"),
    ("POST", "/connections/{id}/test"),
    ("POST", "/connections/{id}/data/browse"),
    ("POST", "/connections/{id}/data/preview"),
    ("POST", "/connections/{id}/data/export"),
    ("POST", "/connections/{id}/exports"),
    ("POST", "/schema-diff"),
    ("PUT", "/history/{id}/pin"),
    ("POST", "/queries"),
    ("PUT", "/queries/{id}/pin"),
    ("POST", "/collections"),
    ("POST", "/snippets"),
    ("POST", "/plans"),
    ("PUT", "/connections/{id}/diagram-layouts/{schema}"),
    ("PUT", "/workspace/tabs"),
    ("PUT", "/workspace/settings"),
];

/// Reads refused to demo accounts: they show other visitors' details.
const DENIED_READS: &[&str] = &[
    "/auth/sessions",
    "/audit-events",
    "/audit-events/export",
    "/workspaces/{id}/invitations",
];

/// Whether a demo account may call `route` (the matched route, with or
/// without the `/api` prefix; `None` when no route matched).
pub fn allows(method: &Method, route: Option<&str>) -> bool {
    let route = route.map(|r| r.strip_prefix("/api").unwrap_or(r));
    if *method == Method::GET || *method == Method::HEAD {
        return !route.is_some_and(|r| DENIED_READS.contains(&r));
    }
    let Some(route) = route else { return false };
    ALLOWED_WRITES
        .iter()
        .any(|(m, r)| *m == method.as_str() && *r == route)
}

/// Example queries for the sample database (see `scripts/sample-db`).
const EXAMPLES: &[(&str, &str, &str, &[&str])] = &[
    (
        "Headcount and payroll by department",
        "Active employees, average salary and total payroll per department.",
        "select d.name as department,\n       count(*) as employees,\n       round(avg(e.salary)) as avg_salary,\n       sum(e.salary) as payroll\nfrom public.employees e\njoin public.departments d on d.id = e.department_id\nwhere e.is_active\ngroup by d.name\norder by payroll desc;",
        &["hr", "aggregates"],
    ),
    (
        "Top customers by revenue",
        "The ten customers who spent the most, excluding cancelled orders.",
        "select c.name, c.country,\n       count(*) as orders,\n       sum(o.total) as revenue\nfrom sales.customers c\njoin sales.orders o on o.customer_id = c.id\nwhere o.status <> 'cancelled'\ngroup by c.id, c.name, c.country\norder by revenue desc\nlimit 10;",
        &["sales", "joins"],
    ),
    (
        "Monthly revenue trend",
        "Paid and shipped revenue per month.",
        "select date_trunc('month', ordered_at)::date as month,\n       count(*) as orders,\n       sum(total) as revenue\nfrom sales.orders\nwhere status in ('paid', 'shipped')\ngroup by 1\norder by 1;",
        &["sales", "time series"],
    ),
    (
        "Order status breakdown",
        "Share of orders in each status, with a window function.",
        "select status,\n       count(*) as orders,\n       round(100.0 * count(*) / sum(count(*)) over (), 1) as percent\nfrom sales.orders\ngroup by status\norder by orders desc;",
        &["sales", "window functions"],
    ),
    (
        "Reporting lines",
        "Each employee's chain of managers, with a recursive CTE.",
        "with recursive chain as (\n    select id, first_name || ' ' || last_name as name, manager_id, 0 as depth\n    from public.employees\n    where manager_id is null\n  union all\n    select e.id, e.first_name || ' ' || e.last_name, e.manager_id, c.depth + 1\n    from public.employees e\n    join chain c on e.manager_id = c.id\n    where c.depth < 5\n)\nselect depth, count(*) as employees\nfrom chain\ngroup by depth\norder by depth;",
        &["hr", "recursive"],
    ),
    (
        "Revenue by country (view)",
        "Reads the sales.revenue_by_country view.",
        "select *\nfrom sales.revenue_by_country\norder by revenue desc;",
        &["sales", "views"],
    ),
];

/// Removes old visitor data and restores the examples for every demo account.
pub async fn maintain(state: &AppState) -> AppResult<()> {
    let db = &state.db;
    let ids = users::demo_ids(db).await?;
    if ids.is_empty() {
        return Ok(());
    }
    let removed = repo::purge(db, &ids, RETENTION_HOURS).await?;
    if removed > 0 {
        tracing::info!(removed, "demo account data reset");
    }
    for user in ids {
        ensure_examples(state, user).await?;
    }
    Ok(())
}

/// Adds the example queries to a demo account's workspace when it has no
/// saved queries (just set up, or reset).
pub async fn ensure_examples(state: &AppState, user: Uuid) -> AppResult<()> {
    let db = &state.db;
    let Some((workspace_id, saved, connection_id)) = repo::seed_target(db, user).await? else {
        return Ok(());
    };
    if saved > 0 {
        return Ok(());
    }
    for (name, description, sql, tags) in EXAMPLES {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        library::insert_saved(
            db,
            &library::SavedQueryRow {
                id: Uuid::new_v4(),
                user_id: user,
                workspace_id,
                name,
                description: Some(description),
                sql_content: sql,
                connection_id,
                collection_id: None,
                tags: &tags,
            },
        )
        .await?;
    }
    tracing::info!(%user, "demo example queries restored");
    Ok(())
}

/// Runs `maintain` at startup and then every ten minutes, so a newly set up
/// demo account gets its examples quickly (purging is by age, so running
/// often is cheap and idempotent).
pub fn spawn_maintenance(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(600));
        loop {
            interval.tick().await;
            if let Err(err) = maintain(&state).await {
                tracing::warn!(error = %err, "demo account maintenance failed");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_allowed_except_other_visitors_details() {
        assert!(allows(&Method::GET, Some("/api/connections")));
        assert!(allows(&Method::GET, Some("/api/history")));
        assert!(allows(&Method::GET, None));
        assert!(!allows(&Method::GET, Some("/api/auth/sessions")));
        assert!(!allows(&Method::GET, Some("/api/audit-events")));
        assert!(!allows(&Method::GET, Some("/audit-events/export")));
    }

    #[test]
    fn only_listed_writes_are_allowed() {
        for (method, route) in [
            ("POST", "/api/query/execute"),
            ("POST", "/api/query/{execution_id}/cancel"),
            ("POST", "/api/queries"),
            ("PUT", "/api/workspace/tabs"),
            ("POST", "/api/auth/logout"),
        ] {
            let m = Method::from_bytes(method.as_bytes()).unwrap();
            assert!(allows(&m, Some(route)), "{method} {route}");
        }
        for (method, route) in [
            ("POST", "/api/auth/password"),
            ("POST", "/api/auth/2fa/enroll"),
            ("DELETE", "/api/auth/sessions"),
            ("POST", "/api/connections"),
            ("PUT", "/api/connections/{id}"),
            ("DELETE", "/api/connections/{id}"),
            ("PUT", "/api/connections/{id}/grants/{user_id}"),
            ("POST", "/api/workspaces"),
            ("POST", "/api/connections/{id}/data/apply"),
            ("POST", "/api/connections/{id}/imports"),
            ("POST", "/api/connections/{id}/mock-data/run"),
            ("POST", "/api/migrations/{id}/apply"),
            (
                "POST",
                "/api/connections/{id}/monitor/backends/{pid}/terminate",
            ),
            ("DELETE", "/api/queries/{id}"),
            ("DELETE", "/api/history"),
        ] {
            let m = Method::from_bytes(method.as_bytes()).unwrap();
            assert!(!allows(&m, Some(route)), "{method} {route}");
        }
        // Unknown routes are refused for anything but reads.
        assert!(!allows(&Method::POST, None));
    }

    #[test]
    fn allow_list_names_real_methods() {
        for (method, route) in ALLOWED_WRITES {
            assert!(["POST", "PUT", "DELETE"].contains(method), "{method}");
            assert!(route.starts_with('/'), "{route}");
        }
    }
}
