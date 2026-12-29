//! `el1read`, `el1write` and `market` for JavaScript: the calls they make and how the answers read. Nothing here
//! sends or signs.
//!
//! Integers of 64 bits and more are a `bigint` on both sides, smaller ones a `number`. Bytes are `0x`
//! hex. Prices and sizes of an order are decimal strings, so no float is ever involved.
//!
//! **Every exported function takes owned `JsValue`s**, never a `&JsValue` beside a `&str`. When such a
//! string is missing, wasm-bindgen's code throws before it has put the borrowed values down and still
//! takes them back up, and every later call then reads the wrong ones.

mod action;
mod argument;
mod market;
mod read;
mod value;
mod write;
