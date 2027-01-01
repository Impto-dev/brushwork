//! What a script says about itself, and the settings the user can change.

use crate::{Place, Tool};
use mlua::{Error, Lua, Result, Table, Value};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, Serialize)]
pub struct Setting {
    pub name: String,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Kind {
    Number {
        default: f64,
        low: f64,
        high: f64,
        step: f64,
    },
    Check {
        default: bool,
    },
    Choice {
        default: String,
        choices: Vec<String>,
    },
    /// Empty means the texture that is picked right now.
    Texture {
        default: String,
    },
    Model {
        default: String,
    },
}

#[derive(Default)]
pub struct Reader {
    tool: Option<Tool>,
    settings: Vec<Setting>,
}

const MOST: usize = 40;

impl Reader {
    fn add(&mut self, name: String, kind: Kind) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::runtime("A setting needs a name."));
        }
        if self.settings.iter().any(|s| s.name == name) {
            return Err(Error::runtime(format!(
                "There are two settings called {name}."
            )));
        }
        if self.settings.len() >= MOST {
            return Err(Error::runtime(format!(
                "A script can have at most {MOST} settings."
            )));
        }
        self.settings.push(Setting { name, kind });
        Ok(())
    }

    pub fn finish(&mut self) -> Tool {
        let mut tool = self.tool.take().unwrap_or(Tool {
            name: "Script".into(),
            by: String::new(),
            about: String::new(),
            icon: "script".into(),
            place: Place::Point,
            tip: tip(Place::Point).into(),
            settings: Vec::new(),
        });
        tool.settings = std::mem::take(&mut self.settings);
        tool
    }
}

fn tip(place: Place) -> &'static str {
    match place {
        Place::Point => "Click where it should go",
        Place::Line => "Drag a line along the floor",
        Place::Area => "Drag a rectangle on the floor",
        Place::Selection => "Select what it should change",
    }
}

pub fn add(lua: &Lua, reader: &Rc<RefCell<Reader>>) -> Result<()> {
    let r = reader.clone();
    let tool = lua.create_function(move |_, t: Table| {
        const KNOWN: [&str; 6] = ["name", "by", "about", "icon", "place", "tip"];
        crate::map::known(&t, "tool", &KNOWN)?;
        let text =
            |key: &str| -> Result<String> { Ok(t.get::<Option<String>>(key)?.unwrap_or_default()) };
        let place = match text("place")?.as_str() {
            "" | "point" => Place::Point,
            "line" => Place::Line,
            "area" => Place::Area,
            "selection" => Place::Selection,
            other => {
                return Err(Error::runtime(format!(
                    "place is point, line, area or selection, not {other}."
                )))
            }
        };
        let or = |text: String, other: &str| if text.is_empty() { other.into() } else { text };
        r.borrow_mut().tool = Some(Tool {
            name: or(text("name")?, "Script"),
            by: text("by")?,
            about: text("about")?,
            icon: or(text("icon")?, "script"),
            place,
            tip: or(text("tip")?, tip(place)),
            settings: Vec::new(),
        });
        Ok(())
    })?;
    let setting = lua.create_table()?;
    let r = reader.clone();
    type Number = (String, f64, Option<f64>, Option<f64>, Option<f64>);
    let number = move |_: &Lua, (name, default, low, high, step): Number| {
        let low = low.unwrap_or(default.min(0.0));
        let high = high.unwrap_or((default * 4.0).max(100.0));
        let whole = [default, low, high].iter().all(|n| n.fract() == 0.0);
        let step = step.unwrap_or(if whole { 1.0 } else { (high - low) / 100.0 });
        let sound = [default, low, high, step].iter().all(|n| n.is_finite());
        if !sound || low >= high || step <= 0.0 {
            return Err(Error::runtime(format!(
                "{name} needs a start value, a lowest and a highest number, in that order."
            )));
        }
        let default = default.clamp(low, high);
        let kind = Kind::Number {
            default,
            low,
            high,
            step,
        };
        r.borrow_mut().add(name, kind)
    };
    setting.set("number", lua.create_function(number)?)?;
    let r = reader.clone();
    let check = move |_: &Lua, (name, default): (String, Option<bool>)| {
        let default = default.unwrap_or(false);
        r.borrow_mut().add(name, Kind::Check { default })
    };
    setting.set("check", lua.create_function(check)?)?;
    let r = reader.clone();
    let choice = move |_: &Lua, (name, choices): (String, Vec<String>)| {
        let default = choices.first().cloned();
        let default = default.ok_or(Error::runtime(format!("{name} needs a list of choices.")))?;
        r.borrow_mut().add(name, Kind::Choice { default, choices })
    };
    setting.set("choice", lua.create_function(choice)?)?;
    let r = reader.clone();
    let texture = move |_: &Lua, (name, default): (String, Option<String>)| {
        let default = default.unwrap_or_default().to_lowercase();
        r.borrow_mut().add(name, Kind::Texture { default })
    };
    setting.set("texture", lua.create_function(texture)?)?;
    let r = reader.clone();
    let model = move |_: &Lua, (name, default): (String, Option<String>)| {
        let default = default.unwrap_or_default().to_lowercase();
        r.borrow_mut().add(name, Kind::Model { default })
    };
    setting.set("model", lua.create_function(model)?)?;
    crate::map::strict(lua, &setting, "setting.")?;
    lua.globals().set("tool", tool)?;
    lua.globals().set("setting", setting)
}

/// The settings as the script sees them. Anything missing or odd becomes the start value.
pub fn values(
    lua: &Lua,
    settings: &[Setting],
    given: &HashMap<String, serde_json::Value>,
) -> Result<Table> {
    let out = lua.create_table()?;
    for s in settings {
        let v = given.get(&s.name);
        let text = |default: &String| {
            let text = v.and_then(|v| v.as_str()).filter(|t| !t.is_empty());
            text.unwrap_or(default).to_string()
        };
        match &s.kind {
            Kind::Number {
                default, low, high, ..
            } => {
                let n = v.and_then(|v| v.as_f64()).unwrap_or(*default);
                out.set(s.name.as_str(), n.clamp(*low, *high))?;
            }
            Kind::Check { default } => {
                out.set(
                    s.name.as_str(),
                    v.and_then(|v| v.as_bool()).unwrap_or(*default),
                )?;
            }
            Kind::Choice { default, choices } => {
                let picked = Some(text(default)).filter(|t| choices.contains(t));
                out.set(s.name.as_str(), picked.as_ref().unwrap_or(default).as_str())?;
            }
            Kind::Texture { default } | Kind::Model { default } => {
                let picked = text(default);
                let picked = (!picked.is_empty()).then_some(picked);
                out.set(
                    s.name.as_str(),
                    picked.map_or(Value::Boolean(false), |t| {
                        lua.create_string(t).map_or(Value::Nil, Value::String)
                    }),
                )?;
            }
        }
    }
    let wrong = lua.create_function(|_, (_, key): (Table, String)| -> Result<()> {
        Err(Error::runtime(format!("There is no setting called {key}.")))
    })?;
    let meta = lua.create_table()?;
    meta.set("__index", wrong)?;
    out.set_metatable(Some(meta))?;
    Ok(out)
}
