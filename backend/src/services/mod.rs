//! Business logic. Services are constructed per request from [`AppState`]
//! (cheap borrows) and are independent of HTTP types.
//!
//! [`AppState`]: crate::state::AppState

pub mod account;
pub mod admin;
pub mod api_tokens;
pub mod assistant;
pub mod audit;
pub mod audit_log;
pub mod auth;
pub mod authz;
pub mod connections;
pub mod dashboards;
pub mod data_jobs;
pub mod data_studio;
pub mod ddl;
pub mod demo;
pub mod diagrams;
pub mod execution;
pub mod export;
pub mod import;
pub mod import_parse;
pub mod library;
pub mod mailer;
pub mod migrations;
pub mod mock_data;
pub mod mock_gen;
pub mod monitoring;
pub mod performance;
pub mod schedules;
pub mod schema;
pub mod schema_diff;
pub mod shared_state;
pub mod shares;
pub mod sql_builder;
pub mod target_db;
pub mod value_decode;
pub mod workspace;
pub mod workspaces;
