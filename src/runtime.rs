use crate::{collector::Collector, planner::Layout, Error, Options, Trace};
use jaq_core::{
    data::HasLut,
    load::{Arena, File, Loader},
    native, unwrap_valr, Compiler, Ctx, DataT, Filter, Lut, Native, Vars,
};
use jaq_json::{Num, Val};
use serde_json::Value;
use std::cell::RefCell;

pub(crate) struct Engine;
#[derive(Clone, Copy)]
pub(crate) struct Session<'a> {
    lut: &'a Lut<Engine>,
    collector: &'a RefCell<Collector>,
    layout: &'a Layout,
    failure: &'a RefCell<Option<Error>>,
}
impl DataT for Engine {
    type V<'a> = Val;
    type Data<'a> = Session<'a>;
}
impl<'a> HasLut<'a, Engine> for Session<'a> {
    fn lut(&self) -> &'a Lut<Engine> {
        self.lut
    }
}

pub(crate) fn compile(code: &str, probe: Option<&'static str>) -> Result<Filter<Engine>, Error> {
    let defs = jaq_core::defs()
        .chain(jaq_std::defs())
        .chain(jaq_json::defs());
    let arena = Arena::default();
    let modules = Loader::new(defs)
        .load(&arena, File { code, path: () })
        .map_err(|e| Error::Compile {
            message: format!("{:?}", e[0].1),
        })?;
    let observer = Native::<Engine>::new(|(mut ctx, value)| {
        let Val::Num(Num::Int(stage)) = ctx.pop_var() else {
            unreachable!("planner emits integer IDs")
        };
        let session = ctx.data();
        let result = session
            .collector
            .borrow_mut()
            .emit(session.layout, stage as usize, &value);
        native::bome(match result {
            Ok(()) => Ok(value),
            Err(error) => {
                session.failure.replace(Some(error));
                Err(jaq_core::Error::str("trace stopped"))
            }
        })
    });
    let funs = jaq_core::funs()
        .chain(jaq_std::funs())
        .chain(jaq_json::funs());
    // wasm32-unknown-unknown has no host clock. Calling SystemTime::now traps.
    #[cfg(target_arch = "wasm32")]
    let funs = funs.map(|(name, args, fun)| {
        let fun = if name == "now" {
            Native::<Engine>::new(|_| {
                native::bome(Err(jaq_core::Error::str(
                    "now requires a host clock unavailable in WASM",
                )))
            })
        } else {
            fun
        };
        (name, args, fun)
    });
    Compiler::default()
        .with_funs(funs.chain(probe.map(|name| (name, native::v(1), observer))))
        .compile(modules)
        .map_err(|errors| {
            let (symbol, kind) = &errors[0].1[0];
            Error::Compile {
                message: format!("undefined {} '{symbol}'", kind.as_str()),
            }
        })
}

pub(crate) fn execute(
    filter: &Filter<Engine>,
    layout: &Layout,
    input: Value,
    options: Options,
) -> Result<Trace, Error> {
    let collector = RefCell::new(Collector::new(layout, options));
    let failure = RefCell::new(None);
    let session = Session {
        lut: &filter.lut,
        collector: &collector,
        layout,
        failure: &failure,
    };
    let ctx = Ctx::<Engine>::new(session, Vars::new([]));
    let input = serde_json::from_value(input).map_err(|e| Error::Runtime {
        message: e.to_string(),
    })?;
    collector.borrow_mut().start(&input);
    for item in filter.id.run((ctx, input)).map(unwrap_valr) {
        if let Some(error) = failure.take() {
            return Err(error);
        }
        let value = item.map_err(|e| Error::Runtime {
            message: e.to_string(),
        })?;
        collector.borrow_mut().output(&value)?;
    }
    if let Some(error) = failure.take() {
        return Err(error);
    }
    Ok(collector.into_inner().finish(layout))
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn baseline(code: &str, input: Value) -> Result<Vec<Value>, Error> {
    Ok(execute(
        &compile(code, None)?,
        &Layout::default(),
        input,
        Options::default(),
    )?
    .output)
}
