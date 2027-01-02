//! The tuner window. Sound comes in through [`input`], [`engine`] measures it on its
//! own thread, and the views only draw what they are given.

pub mod app;
pub mod engine;
pub mod help;
pub mod i18n;
pub mod input;
pub mod keeper;
pub mod microphone;
pub mod pace;
pub mod pad;
pub mod screens;
pub mod session;
pub mod signal;
pub mod speaker;
pub mod staff;
pub mod state;
pub mod theme;
pub mod update;
pub mod view;
pub mod widgets;
pub mod work;
