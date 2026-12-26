//! JavaScript arguments as Rust values. A value of the wrong kind is refused, never converted, and so
//! is a property nobody reads: a misspelled `reduceOnly` must not turn into an order that opens.

use df_elysium_core::el1read::{PriceKind, Side};
use df_elysium_core::el1write::{Abstraction, BorrowLendOp, Lane, OutcomeOp, Tif};
use df_elysium_core::utils::{Address, Dec, hex};
use df_elysium_core::{B256, U256};
use js_sys::{Array, BigInt, Number, Object, Reflect};
use wasm_bindgen::{JsCast, JsError, JsValue};

/// What was wrong, in words.
pub type Bad = String;

pub trait FromJs: Sized {
    fn from_js(value: &JsValue) -> Result<Self, Bad>;
}

/// Any value of a type, for a read built only to decode an answer, which does not depend on its
/// arguments.
pub trait Any {
    fn any() -> Self;
}

/// Puts the name of the value before what was wrong with it.
pub fn named<T>(name: &str, result: Result<T, Bad>) -> Result<T, Bad> {
    result.map_err(|bad| format!("{name}: {bad}"))
}

/// One argument of a function, by its name.
pub fn given<T: FromJs>(name: &str, value: &JsValue) -> Result<T, JsError> {
    named(name, T::from_js(value)).map_err(|bad| JsError::new(&bad))
}

/// The digits of a `bigint`, or of a `number` that is a safe integer.
fn digits(value: &JsValue) -> Result<String, Bad> {
    if !value.is_bigint() && !Number::is_safe_integer(value) {
        return Err(match value.as_f64() {
            Some(_) => "not a whole number, or too large for a `number`: use a bigint".to_owned(),
            None => "not a bigint or a whole number".to_owned(),
        });
    }
    let text = BigInt::new(value).ok().and_then(|value| value.to_string(10).ok());
    text.map(String::from).ok_or_else(|| "not a whole number".to_owned())
}

macro_rules! integers {
    ($($type:ty),*) => {
        $(
            impl FromJs for $type {
                fn from_js(value: &JsValue) -> Result<Self, Bad> {
                    let digits = digits(value)?;
                    digits.parse().map_err(|_| format!("{digits} is out of range for {}", stringify!($type)))
                }
            }
            impl Any for $type { fn any() -> Self { 0 } }
        )*
    };
}
integers!(u8, i8, u16, u32, u64, u128);

impl FromJs for U256 {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        let digits = digits(value)?;
        U256::from_decimal(&digits).map_err(|_| format!("{digits} is out of range for uint256"))
    }
}

impl FromJs for bool {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        value.as_bool().ok_or_else(|| "not a boolean".to_owned())
    }
}

impl FromJs for String {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        value.as_string().ok_or_else(|| "not a string".to_owned())
    }
}

impl FromJs for Address {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        String::from_js(value)?.parse().map_err(|bad: df_elysium_core::utils::BadAddress| bad.to_string())
    }
}

impl Any for Address {
    fn any() -> Self {
        Address::ZERO
    }
}

impl FromJs for B256 {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        hex::decode_array(&prefixed(value)?).map(B256).map_err(|bad| bad.to_string())
    }
}

/// Bytes, given as `0x` hex.
impl FromJs for Vec<u8> {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        hex::decode(&prefixed(value)?).map_err(|bad| bad.to_string())
    }
}

impl Any for Vec<u8> {
    fn any() -> Self {
        Vec::new()
    }
}

fn prefixed(value: &JsValue) -> Result<String, Bad> {
    let text = String::from_js(value)?;
    if text.starts_with("0x") { Ok(text) } else { Err("not 0x hex".to_owned()) }
}

/// A price or a size. A `number` is refused: 0.1 is not one tenth in it.
impl FromJs for Dec {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        let text = value.as_string().ok_or_else(|| "not a string; write a price or size as \"0.1\"".to_owned())?;
        text.parse().map_err(|_| format!("`{text}` is not a decimal"))
    }
}

/// A name for each value, and the ones to choose from when it is none of them.
macro_rules! choices {
    ($type:ident { $($name:literal => $variant:ident),* $(,)? }) => {
        impl FromJs for $type {
            fn from_js(value: &JsValue) -> Result<Self, Bad> {
                match value.as_string().as_deref() {
                    $( Some($name) => Ok($type::$variant), )*
                    _ => Err(concat!("not one of", $( " `", $name, "`", )*).to_owned()),
                }
            }
        }
    };
}

choices!(Side { "bids" => Bids, "asks" => Asks });
choices!(PriceKind { "mark" => Mark, "oracle" => Oracle, "spot" => Spot });
choices!(Lane { "canonical" => Canonical, "attested" => Attested });
choices!(Tif { "alo" => Alo, "gtc" => Gtc, "ioc" => Ioc });
choices!(BorrowLendOp { "supply" => Supply, "withdraw" => Withdraw, "borrow" => Borrow, "repay" => Repay });
choices!(Abstraction {
    "disabled" => Disabled, "unifiedAccount" => UnifiedAccount, "portfolioMargin" => PortfolioMargin,
});
choices!(OutcomeOp {
    "splitOutcome" => SplitOutcome, "mergeOutcome" => MergeOutcome, "mergeQuestion" => MergeQuestion,
    "negateOutcome" => NegateOutcome,
});

impl Any for Side {
    fn any() -> Self {
        Side::Bids
    }
}

impl Any for PriceKind {
    fn any() -> Self {
        PriceKind::Mark
    }
}

impl Any for Lane {
    fn any() -> Self {
        Lane::Canonical
    }
}

/// The properties of an object. [`Properties::finish`] refuses any that were not asked for.
pub struct Properties {
    object: Object,
    asked: Vec<&'static str>,
}

impl Properties {
    pub fn of(value: &JsValue) -> Result<Properties, Bad> {
        match value.dyn_ref::<Object>() {
            Some(object) if !Array::is_array(value) => Ok(Properties { object: object.clone(), asked: Vec::new() }),
            _ => Err("not an object".to_owned()),
        }
    }

    fn value(&mut self, name: &'static str) -> Option<JsValue> {
        self.asked.push(name);
        let value = Reflect::get(&self.object, &JsValue::from_str(name)).ok()?;
        (!value.is_undefined()).then_some(value)
    }

    pub fn required<T: FromJs>(&mut self, name: &'static str) -> Result<T, Bad> {
        named(name, self.value(name).ok_or_else(|| "missing".to_owned()).and_then(|value| T::from_js(&value)))
    }

    pub fn optional<T: FromJs>(&mut self, name: &'static str) -> Result<Option<T>, Bad> {
        self.value(name).map(|value| named(name, T::from_js(&value))).transpose()
    }

    /// A required list, each element read by `read`.
    pub fn list<T>(&mut self, name: &'static str, read: impl Fn(&JsValue) -> Result<T, Bad>) -> Result<Vec<T>, Bad> {
        let value = self.value(name).ok_or_else(|| format!("{name}: missing"))?;
        let list: &Array = value.dyn_ref().ok_or_else(|| format!("{name}: not an array"))?;
        list.iter().enumerate().map(|(at, value)| named(&format!("{name}[{at}]"), read(&value))).collect()
    }

    pub fn finish(self) -> Result<(), Bad> {
        let keys = Object::keys(&self.object);
        match keys.iter().filter_map(|key| key.as_string()).find(|key| !self.asked.contains(&key.as_str())) {
            Some(key) => Err(format!("`{key}` is not a property here; there is {}", self.asked.join(", "))),
            None => Ok(()),
        }
    }
}
