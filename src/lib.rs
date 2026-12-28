//! A native port of Excalidraw, for Windows and Linux.

pub mod agent;
pub mod ai;
#[cfg(not(windows))]
#[path = "linux/alt.rs"]
pub mod alt;
pub mod app;
#[cfg(not(windows))]
#[path = "linux/appimage.rs"]
pub mod appimage;
pub mod browse;
pub mod canvas;
pub mod chart;
pub mod chart_window;
pub mod color;
pub mod commands;
pub mod numbers;
pub mod crop;
pub mod find;
pub mod pick;
pub mod connect;
pub mod describe;
pub mod diagram;
pub mod editor;
pub mod elbow;
pub mod embed;
pub mod export;
pub mod export_window;
pub mod hyperlink;
pub mod files;
pub mod fill;
pub mod flowchart;
pub mod freehand;
pub mod geom;
pub mod home;
pub mod icons;
pub mod keys;
pub mod lang;
pub mod layout;
pub mod library;
pub mod link;
pub mod mcp;
pub mod mermaid;
pub mod minimap;
pub mod model;
pub mod note;
pub mod pdf;
pub mod pptx;
pub mod preferences;
pub mod present;
pub mod raster;
pub mod recognize;
pub mod rough;
#[cfg_attr(not(windows), path = "linux/secret.rs")]
pub mod secret;
#[cfg(windows)]
pub mod savewindow;
pub mod shape;
pub mod side;
#[cfg_attr(not(windows), path = "linux/single.rs")]
pub mod single;
pub mod snapping;
pub mod text;
pub mod trail;
pub mod ui;
pub mod update;
#[cfg_attr(not(windows), path = "linux/window.rs")]
pub mod window;
pub mod convert;
pub mod pie;
