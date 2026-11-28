#![allow(dead_code)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::should_implement_trait)]
#![allow(clippy::return_self_not_must_use)]
#![allow(clippy::module_name_repetitions)]

pub mod about;
pub mod app;
pub mod art_library;
pub mod assistant;
pub mod barcode;
pub mod bridge;
pub mod centerline;
pub mod checkpoints;
pub mod cli;
pub mod color;
pub mod commands;
pub mod config;
pub mod constraints;
pub mod document;
pub mod editor;
pub mod errors;
pub mod export;
pub mod gcode;
pub mod geometry;
pub mod history;
pub mod image_test;
pub mod import;
pub mod inspection;
pub mod jobs;
pub mod layers;
pub mod layout;
pub mod licenses;
pub mod machines;
pub mod material_test;
pub mod mcp;
pub mod mcp_content;
pub mod mcp_http;
pub mod objects;
pub mod operations;
pub mod parameters;
pub mod policy;
pub mod preflight;
pub mod print;
pub mod profiles;
pub mod project_archive;
pub mod raster;
pub mod recipes;
pub mod regmarks;
pub mod report;
pub mod task;
pub mod textfont;
pub mod theme;
pub mod trace;
pub mod ui;
pub mod vectorize;
