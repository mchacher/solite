//! The one native function of a script context, `N(op, handle, generation, ...)` (spec 088), and
//! what the engine runs in a call: the thin layer (`shim.js`) reaches the engine only through `N`,
//! and the engine calls the thin layer only through its entry points.
//!
//! `N` is one function for every operation: a function object and its box cost memory in every
//! context, and a context is made for each recipe. Each operation is a function of its own here,
//! never inlined into the dispatcher: `N` runs at the deepest point of a script's recursion, on
//! the engine thread's stack.

use super::*;

// The operations of `N`.
const SLOT: u32 = 1;
const ON: u32 = 2;
const ON_ZONE: u32 = 3;
const ON_MOTION: u32 = 4;
const GET: u32 = 5;
const ORDER: u32 = 6;
const AFTER: u32 = 7;
const EVERY: u32 = 8;
const AT: u32 = 9;
const CANCEL: u32 = 10;
const NOW: u32 = 11;
const ST_SET: u32 = 12;
const ST_GET: u32 = 13;
const ST_DEL: u32 = 14;
const ROOM: u32 = 15;
const LOG: u32 = 16;
const FAIL: u32 = 17;
const FACTS: u32 = 18;
const ZONE_FACTS: u32 = 19;
const WALL: u32 = 20;
const NA: u32 = 21;

/// The operations of `N` by name, replaced in the thin layer's text as `@NAME@`.
pub(in crate::recipes::script) const OPS: [(&str, u32); 21] = [
    ("SLOT", SLOT),
    ("ON", ON),
    ("ON_ZONE", ON_ZONE),
    ("ON_MOTION", ON_MOTION),
    ("GET", GET),
    ("ORDER", ORDER),
    ("AFTER", AFTER),
    ("EVERY", EVERY),
    ("AT", AT),
    ("CANCEL", CANCEL),
    ("NOW", NOW),
    ("ST_SET", ST_SET),
    ("ST_GET", ST_GET),
    ("ST_DEL", ST_DEL),
    ("ROOM", ROOM),
    ("LOG", LOG),
    ("FAIL", FAIL),
    ("FACTS", FACTS),
    ("ZONE_FACTS", ZONE_FACTS),
    ("WALL", WALL),
    ("NA", NA),
];

/// The arguments of one call of `N`: handle, generation and the table of callbacks (bound by the
/// thin layer to an instance, or 0 for what belongs to none), the operation, then the script's own
/// arguments, or what the thin layer made of them, from `USER` on. A coercion that can run the script's
/// own code (`String(x)`, `JSON.stringify`) is the thin layer's, made before the call: this
/// function runs deeper in the stack, and the script's code must not.
struct Args<'a, 'js> {
    ctx: &'a Ctx<'js>,
    v: &'a [Value<'js>],
}

/// The room a native call keeps below the script's stack limit.
const NATIVE_STACK_ROOM: usize = 1536;

/// The index of the script's first own argument of a bound operation.
const USER: usize = 4;

impl<'js> Args<'_, 'js> {
    fn at(&self, i: usize) -> Value<'js> {
        self.v
            .get(i)
            .cloned()
            .unwrap_or_else(|| Value::new_undefined(self.ctx.clone()))
    }

    /// The script's `i`th own argument.
    fn user(&self, i: usize) -> Value<'js> {
        self.at(USER + i)
    }

    fn number(&self, i: usize) -> f64 {
        self.v.get(i).and_then(Value::as_number).unwrap_or(0.0)
    }

    fn handle(&self) -> u32 {
        self.number(0) as u32
    }

    fn generation(&self) -> u32 {
        self.number(1) as u32
    }

    /// The instance's table of callbacks, by id (bound by the thin layer).
    fn callbacks(&self) -> rquickjs::Result<Object<'js>> {
        Object::from_js(self.ctx, self.at(2))
    }

    /// An argument that is a text, converted as a typed parameter of a native function is: a text
    /// with a lone surrogate is a thrown `TypeError`.
    fn text(&self, i: usize) -> rquickjs::Result<String> {
        String::from_js(self.ctx, self.at(i))
    }
}

fn undefined<'js>(ctx: &Ctx<'js>) -> Value<'js> {
    Value::new_undefined(ctx.clone())
}

fn int<'js>(ctx: &Ctx<'js>, n: i64) -> Value<'js> {
    match i32::try_from(n) {
        Ok(n) => Value::new_int(ctx.clone(), n),
        Err(_) => Value::new_float(ctx.clone(), n as f64),
    }
}

fn refuse(ctx: &Ctx<'_>, refusal: Refusal) -> rquickjs::Error {
    let Refusal::Error(text) = refusal;
    throw(ctx, &text)
}

/// Runs an operation that can grow the instance's book (spec 098, R2). Before it, `MAX_BOOK_STEP`
/// more bytes must fit the recipe's share and the runtime's limit, counted live; otherwise it is
/// refused as an allocation QuickJS was refused: the script gets `out of memory`, and the recipe
/// fails alone (the call ends as one whose allocation was refused). After it, the book's growth
/// is charged to the recipe.
fn grow<'js, T>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    instance: &Instance,
    op: impl FnOnce(&mut Book) -> Result<T, Refusal>,
) -> rquickjs::Result<T> {
    if !cx.slot.book_fits(MAX_BOOK_STEP, Some(ctx)) {
        cx.slot.refuse_book();
        return Err(throw(ctx, "out of memory"));
    }
    let mut book = instance.book();
    let result = op(&mut book);
    instance.recharge_to(cx.slot, book.heap_bytes());
    drop(book);
    result.map_err(|r| refuse(ctx, r))
}

/// Whether the text a script gave as a function is one.
fn need_function(ctx: &Ctx<'_>, v: &Value<'_>, what: &str) -> rquickjs::Result<()> {
    if v.is_function() {
        Ok(())
    } else {
        Err(Exception::throw_type(
            ctx,
            &format!("{what}: a function is expected"),
        ))
    }
}

/// Puts the engine's one native function in the context as `__host`; the thin layer takes it and
/// deletes it from the globals.
pub(in crate::recipes::script) fn register<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<()> {
    let n = Function::new(ctx.clone(), |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
        native(&ctx, &args.0)
    })?;
    ctx.globals().set("__host", n)
}

#[inline(never)]
fn native<'js>(ctx: &Ctx<'js>, v: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
    let a = Args { ctx, v };
    let op = a.number(3) as u32;
    // The script's stack is `SCRIPT_STACK_BYTES`, counted by QuickJS at each JavaScript call; the
    // frames of native code are not. A native call this deep, with room left for its own frames
    // and what it calls, is refused as QuickJS refuses a call: the recipe fails as a stack overflow.
    // (The Mac's frames, 64 bits, and a debug build's are several times larger: only the box's
    // 32-bit build checks.)
    if cfg!(target_pointer_width = "32")
        && limits::native_too_deep(
            limits::stack_used(),
            limits::SCRIPT_STACK_BYTES,
            NATIVE_STACK_ROOM,
        )
    {
        return Err(Exception::throw_range(
            ctx,
            "Maximum call stack size exceeded",
        ));
    }
    if !CALL.is_set() {
        // Outside a call (the script's top level): the clock reads 0 and no line is kept.
        return match op {
            WALL => Ok(Value::new_float(ctx.clone(), 0.0)),
            ROOM => Ok(Value::new_bool(ctx.clone(), false)),
            _ => Err(throw(ctx, "the engine is not in a call")),
        };
    }
    CALL.with(|cx| dispatch(ctx, cx, op, &a))
}

#[inline(never)]
fn dispatch<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    op: u32,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    match op {
        SLOT => slot(ctx, cx, a),
        ON => on(ctx, cx, a),
        ON_ZONE => on_zone(ctx, cx, a),
        ON_MOTION => on_motion(ctx, cx, a),
        GET => get(ctx, cx, a),
        ORDER => order(ctx, cx, a),
        AFTER => timer(ctx, cx, a, false),
        EVERY => timer(ctx, cx, a, true),
        AT => at(ctx, cx, a),
        CANCEL => cancel(ctx, cx, a),
        NOW => now(ctx, cx),
        ST_SET => state_set(ctx, cx, a),
        ST_GET => state_get(ctx, cx, a),
        ST_DEL => state_delete(ctx, cx, a),
        ROOM => room(ctx, cx),
        LOG => log(ctx, cx, a),
        FAIL => fail(ctx, cx, a),
        FACTS => facts(ctx, cx, a),
        ZONE_FACTS => zone_facts(ctx, cx, a),
        WALL => Ok(Value::new_float(ctx.clone(), cx.wall as f64)),
        NA => Err(throw(
            ctx,
            &format!("Not available in Solite: {}", a.text(USER)?),
        )),
        _ => Err(throw(ctx, "unknown operation")),
    }
}

/// The instance an API object still belongs to: its handle and its generation. `None` for a stale
/// object (its instance stopped, whatever handle the engine gave again): what it calls changes
/// nothing the engine keeps.
fn live<'a>(cx: &CallCx<'a>, a: &Args<'_, '_>) -> Option<&'a Instance> {
    cx.instances
        .iter()
        .find(|i| i.handle == a.handle() && i.book().generation() == a.generation())
}

// ---- Slots ----

/// A slot argument coerced as a property key, as `hasOwnProperty` does; `None` for a symbol, or a
/// text no slot can have (a lone surrogate).
fn key_of<'js>(ctx: &Ctx<'js>, v: &Value<'js>) -> rquickjs::Result<Option<String>> {
    if v.is_symbol() {
        return Ok(None);
    }
    let atom = Atom::from_value(ctx.clone(), v)?;
    Ok(atom.to_string().ok())
}

/// The index of the slot a script names in the instance's table (an equipment slot only when
/// asked), `undefined` when there is none: the thin layer throws `Unknown slot: <name>` itself,
/// from the very value the script gave. The name is the script's value as a property key (a text,
/// or a symbol): `hasOwnProperty` does not read it any other way. A stale object of an instance
/// that stopped has no table to look in: its call changes nothing, so any index will do.
#[inline(never)]
fn slot<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let Some(instance) = cx.instances.iter().find(|i| i.handle == a.handle()) else {
        return Ok(int(ctx, 0));
    };
    let equipment_only = a.number(USER + 1) != 0.0;
    let found = key_of(ctx, &a.user(0))?.and_then(|key| {
        instance
            .slots
            .iter()
            .position(|s| s.name == key && (!equipment_only || s.kind == SlotKind::Equipment))
    });
    Ok(match found {
        Some(i) => int(ctx, i as i64),
        None => undefined(ctx),
    })
}

// ---- Subscriptions ----

#[inline(never)]
fn on<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let Some(instance) = live(cx, a) else {
        return Ok(undefined(ctx));
    };
    let alias = String::from_js(ctx, a.user(1))?;
    let id = grow(ctx, cx, instance, |book| {
        book.add_equipment(a.number(USER) as u8, &alias, &instance.slots)
    })?;
    a.callbacks()?.set(id, a.user(2))?;
    Ok(undefined(ctx))
}

#[inline(never)]
fn on_zone<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    let Some(instance) = live(cx, a) else {
        return Ok(undefined(ctx));
    };
    let id = grow(ctx, cx, instance, |book| {
        book.add_zone(a.number(USER) as u8)
    })?;
    a.callbacks()?.set(id, a.user(1))?;
    Ok(undefined(ctx))
}

#[inline(never)]
fn on_motion<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    need_function(ctx, &a.user(0), "onMotionReport")?;
    let Some(instance) = live(cx, a) else {
        return Ok(undefined(ctx));
    };
    let id = grow(ctx, cx, instance, Book::add_motion)?;
    a.callbacks()?.set(id, a.user(0))?;
    Ok(undefined(ctx))
}

// ---- Reads and orders ----

fn to_js<'js>(ctx: &Ctx<'js>, value: &EventValue) -> rquickjs::Result<Value<'js>> {
    match value {
        EventValue::Null => Ok(Value::new_null(ctx.clone())),
        EventValue::Bool(b) => Ok(Value::new_bool(ctx.clone(), *b)),
        EventValue::Number(n) => Ok(Value::new_float(ctx.clone(), *n)),
        EventValue::Text(text) => text.as_str().into_js(ctx),
    }
}

/// `get(slot, alias)`: for a zone slot its data, for an equipment slot the value under the alias
/// of each equipment (an array for a list slot, the first value otherwise).
#[inline(never)]
fn get<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let index = a.number(USER) as usize;
    // The slot, as the script gave it, is read as a text: an object that names a slot by its
    // `toString` was accepted as a key and is not a text (a `TypeError`, as it always was).
    String::from_js(ctx, a.user(2))?;
    let alias = String::from_js(ctx, a.user(1))?;
    let instance = cx
        .instance(a.handle())
        .map_err(|message| throw(ctx, &message))?;
    let Some(slot) = instance.slots.get(index) else {
        return Ok(undefined(ctx));
    };
    if slot.kind == SlotKind::Zone {
        let data = slot.ids.first().and_then(|zone| cx.host.zone_data(zone));
        let Some(data) = data else {
            return Ok(Value::new_null(ctx.clone()));
        };
        return match alias.as_str() {
            "motion" => Ok(Value::new_bool(ctx.clone(), data.motion)),
            "luminosity" => data
                .luminosity
                .map_or(Ok(Value::new_null(ctx.clone())), |l| {
                    Ok(Value::new_float(ctx.clone(), l as f64))
                }),
            "motionSensors" => Ok(Value::new_float(
                ctx.clone(),
                f64::from(data.motion_sensors),
            )),
            other => Err(throw(ctx, &format!("Unknown zone data: {other}"))),
        };
    }
    if !slot.list {
        return match slot.ids.first() {
            Some(id) => to_js(ctx, &read(cx.host, id, &alias)),
            None => Ok(undefined(ctx)),
        };
    }
    let array = Array::new(ctx.clone())?;
    for (i, id) in slot.ids.iter().enumerate() {
        array.set(i, to_js(ctx, &read(cx.host, id, &alias))?)?;
    }
    Ok(array.into_value())
}

/// `order(slot, alias, json, only)`, `only` the JSON list of the ids of the slot the order is
/// for (`""`: all of them): the answer is the equipments that did not take it, as
/// `[{id, reason}]`.
#[inline(never)]
fn order<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let index = a.number(USER) as usize;
    String::from_js(ctx, a.user(3))?;
    let alias = String::from_js(ctx, a.user(1))?;
    let value = String::from_js(ctx, a.user(2))?;
    let value: serde_json::Value =
        serde_json::from_str(&value).map_err(|_| throw(ctx, "order: the value cannot be sent"))?;
    let only = String::from_js(ctx, a.user(4))?;
    let only: Option<Vec<String>> = match only.as_str() {
        "" => None,
        text => Some(
            serde_json::from_str(text).map_err(|_| throw(ctx, "order: the ids are not a list"))?,
        ),
    };
    let instance = cx
        .instance(a.handle())
        .map_err(|message| throw(ctx, &message))?;
    let ids = match instance.slots.get(index) {
        Some(s) if s.kind == SlotKind::Equipment => &s.ids[..],
        _ => return Err(throw(ctx, "Unknown slot")),
    };
    let list = Array::new(ctx.clone())?;
    let mut n = 0;
    for id in ids {
        if only.as_ref().is_some_and(|only| !only.contains(id)) {
            continue;
        }
        let reason = match order_one(cx.host, id, &alias, &value) {
            OrderStatus::Sent | OrderStatus::Disabled => continue,
            OrderStatus::NoBinding => format!("no order {alias}"),
            OrderStatus::QueueFull => "queue full".to_string(),
            OrderStatus::Refused => "value refused".to_string(),
        };
        let refused = Object::new(ctx.clone())?;
        refused.set("id", id.as_str())?;
        refused.set("reason", reason)?;
        list.set(n, refused)?;
        n += 1;
    }
    Ok(list.into_value())
}

// ---- Timers ----

/// `after`, `every`: the delay as `dur` read it (a number of milliseconds or a text like "10m").
fn duration<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> rquickjs::Result<u64> {
    let parsed = if let Some(n) = value.as_number() {
        json!(n)
    } else if let Some(text) = value.as_string().and_then(|s| s.to_string().ok()) {
        json!(text)
    } else {
        return Err(throw(
            ctx,
            "a duration is a number of milliseconds or a text like \"10m\"",
        ));
    };
    parse_duration(&parsed).map_err(|message| throw(ctx, &message))
}

#[inline(never)]
fn timer<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
    every: bool,
) -> rquickjs::Result<Value<'js>> {
    let (least, what, text) = match every {
        true => (1000, "every", "every: the period must be at least 1 s"),
        false => (100, "after", "after: the delay must be at least 100 ms"),
    };
    need_function(ctx, &a.user(1), what)?;
    let ms = duration(ctx, &a.user(0))?;
    if ms < least {
        return Err(throw(ctx, text));
    }
    let Some(instance) = live(cx, a) else {
        return Ok(int(ctx, 0));
    };
    let due = cx.mono.saturating_add(ms);
    let id = grow(ctx, cx, instance, |book| {
        book.add_timer(if every {
            NewTimer::Every { due, period: ms }
        } else {
            NewTimer::After { due }
        })
    })?;
    a.callbacks()?.set(id, a.user(1))?;
    Ok(int(ctx, id.into()))
}

/// `at(time, fn)`: the thin layer split the text and read the numbers (`NaN` for a hole); a whole
/// hour of 0 to 23 and a minute of 0 to 59 written with two digits are checked here.
#[inline(never)]
fn at<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let (hour, minute, len) = (a.number(USER), a.number(USER + 1), a.number(USER + 2));
    let fine = (0.0..=23.0).contains(&hour)
        && (0.0..=59.0).contains(&minute)
        && hour.fract() == 0.0
        && minute.fract() == 0.0
        && len == 2.0;
    if !fine {
        return Err(throw(ctx, "at: expected a time like \"07:30\""));
    }
    let Some(instance) = live(cx, a) else {
        return Ok(int(ctx, 0));
    };
    let id = grow(ctx, cx, instance, |book| {
        book.add_timer(NewTimer::At {
            hour: hour as u8,
            minute: minute as u8,
            last: cx.set.then_some(cx.wall),
        })
    })?;
    a.callbacks()?.set(id, a.user(3))?;
    Ok(int(ctx, id.into()))
}

/// `cancel(id)`: true when a timer had exactly that id; its callback is dropped with it.
#[inline(never)]
fn cancel<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let id = a.user(0);
    let found = match (live(cx, a), id.as_number()) {
        (Some(instance), Some(n)) => instance.book().cancel(n),
        _ => false,
    };
    if found {
        a.callbacks()?.remove(Atom::from_value(ctx.clone(), &id)?)?;
    }
    Ok(Value::new_bool(ctx.clone(), found))
}

// ---- The clock ----

/// The instant as `Date.prototype.toISOString` writes it: `2026-11-21T09:12:03.120Z`, with a sign
/// and six digits for a year outside 0 to 9999; `None` past what a `Date` holds.
fn iso(ms: u64) -> Option<String> {
    if ms > 8_640_000_000_000_000 {
        return None;
    }
    let seconds = (ms / 1000) as i64;
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // The civil date of a day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    // Digits written by hand: `format!` would put its frames at the deepest of a script's stack.
    let mut text = String::with_capacity(32);
    if (0..=9999).contains(&year) {
        digits(&mut text, year, 4);
    } else {
        text.push(if year < 0 { '-' } else { '+' });
        digits(&mut text, year.abs(), 6);
    }
    for (separator, value, width) in [
        ('-', month, 2),
        ('-', day, 2),
        ('T', rest / 3600, 2),
        (':', rest % 3600 / 60, 2),
        (':', rest % 60, 2),
        ('.', (ms % 1000) as i64, 3),
    ] {
        text.push(separator);
        digits(&mut text, value, width);
    }
    text.push('Z');
    Some(text)
}

/// `n` in decimal, padded with zeros to `width`.
fn digits(out: &mut String, n: i64, width: usize) {
    let mut buffer = [b'0'; 20];
    let (mut at, mut rest) = (buffer.len(), n);
    while rest > 0 {
        at -= 1;
        buffer[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
    }
    at = at.min(buffer.len() - width);
    out.extend(buffer[at..].iter().map(|b| char::from(*b)));
}

/// `now()`: the call's clock, the home's time of day and the sun, in the keys of Sowel's
/// `getSunlight` after `time`.
#[inline(never)]
fn now<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>) -> rquickjs::Result<Value<'js>> {
    let sun = cx.host.sunlight();
    let object = Object::new(ctx.clone())?;
    let Some(time) = iso(cx.wall) else {
        return Err(Exception::throw_range(ctx, "Invalid time value"));
    };
    object.set("time", time)?;
    // The home's time of day, "HH:MM" in its time zone (UTC when it has none); null while the clock
    // is not set (the box before its first sync), as `at()` waits then.
    let local = (cx.wall / 1000) as i64 + cx.host.utc_offset_seconds(cx.wall);
    let seconds = local.rem_euclid(86_400);
    // The weekday there, 0 = Sunday as `Date.getDay()` (1970-01-01 was a Thursday).
    let day = (local.div_euclid(86_400) + 4).rem_euclid(7);
    if cx.set {
        let mut time = String::with_capacity(5);
        digits(&mut time, seconds / 3600, 2);
        time.push(':');
        digits(&mut time, seconds % 3600 / 60, 2);
        object.set("localTime", time)?;
        object.set("localWeekday", day as i32)?;
    } else {
        object.set("localTime", Value::new_null(ctx.clone()))?;
        object.set("localWeekday", Value::new_null(ctx.clone()))?;
    }
    // Unknown values are `null`, as Sowel's `getSunlight` has them.
    let null = || Value::new_null(ctx.clone());
    object.set(
        "isDaylight",
        sun.is_daylight
            .map_or_else(null, |d| Value::new_bool(ctx.clone(), d)),
    )?;
    for (key, value) in [("sunrise", sun.sunrise), ("sunset", sun.sunset)] {
        object.set(
            key,
            match value {
                Some(text) => text.as_str().into_js(ctx)?,
                None => null(),
            },
        )?;
    }
    Ok(object.into_value())
}

// ---- State ----

#[inline(never)]
fn state_set<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    let (key, json) = (
        String::from_js(ctx, a.user(0))?,
        String::from_js(ctx, a.user(1))?,
    );
    if let Some(instance) = live(cx, a) {
        // A set over the bound is refused with its own text before the share is asked.
        instance
            .book()
            .state_fits(&key, &json)
            .map_err(|r| refuse(ctx, r))?;
        grow(ctx, cx, instance, |book| book.state_set(&key, &json))?;
    }
    Ok(undefined(ctx))
}

#[inline(never)]
fn state_get<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    let key = String::from_js(ctx, a.user(0))?;
    let json = live(cx, a).and_then(|i| i.book().state_get(&key).map(str::to_string));
    // The thin layer parses it (QuickJS's `JSON.parse` checks the stack: not from here).
    match json {
        Some(json) => json.as_str().into_js(ctx),
        None => Ok(undefined(ctx)),
    }
}

#[inline(never)]
fn state_delete<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    let key = String::from_js(ctx, a.user(0))?;
    let found = live(cx, a).is_some_and(|i| i.book().state_delete(&key));
    Ok(Value::new_bool(ctx.clone(), found))
}

// ---- The call's output ----

/// Whether the call can take one more log line; when it cannot, the call says lines were dropped.
#[inline(never)]
fn room<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>) -> rquickjs::Result<Value<'js>> {
    let mut out = cx.out.borrow_mut();
    let room = out.logs.len() < MAX_LOG_LINES_PER_CALL;
    if !room {
        out.dropped = true;
    }
    Ok(Value::new_bool(ctx.clone(), room))
}

#[inline(never)]
fn log<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let (level, text) = (a.number(USER) as u8, a.text(USER + 1)?);
    let mut out = cx.out.borrow_mut();
    if out.logs.len() < MAX_LOG_LINES_PER_CALL {
        out.logs.push((level.min(2), text));
    }
    Ok(undefined(ctx))
}

/// A failure of the recipe as a whole (a stack overflow, no memory): the first one is kept.
#[inline(never)]
fn fail<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let text = a.text(USER)?;
    cx.out.borrow_mut().fail.get_or_insert(text);
    Ok(undefined(ctx))
}

// ---- What `validate` may know ----

/// What a script's `validate` may know of an equipment its own params name: its name, its `type`
/// and `zoneId` (Sowel's fields) and the aliases of its order and data bindings. `null` for any
/// other text (a text with a lone surrogate is none of them).
#[inline(never)]
fn facts<'js>(ctx: &Ctx<'js>, cx: &CallCx<'_>, a: &Args<'_, 'js>) -> rquickjs::Result<Value<'js>> {
    let id = String::from_js(ctx, a.user(0))?;
    // Only what the params under check name as an equipment: any other text (a zone id, a time,
    // an option) gives nothing, and the facts stay out of reach.
    if !cx.named.contains(&id) {
        return Ok(Value::new_null(ctx.clone()));
    }
    match cx.host.equipment(&id) {
        Some(view) => (json!({
            "name": view.name,
            "type": view.kind,
            "zoneId": view.zone_id,
            "orders": view.order_bindings.iter().map(|b| &b.alias).collect::<Vec<_>>(),
            "data": view.data_bindings.iter().map(|b| &b.alias).collect::<Vec<_>>(),
        })
        .to_string()
        .as_str())
        .into_js(ctx),
        None => Ok(Value::new_null(ctx.clone())),
    }
}

/// Whether a zone its own params name exists (Sowel's `Zone not found`): `null` for any other text.
#[inline(never)]
fn zone_facts<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    a: &Args<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
    let id = String::from_js(ctx, a.user(0))?;
    if !cx.named.contains(&id) || cx.host.zone_data(&id).is_none() {
        return Ok(Value::new_null(ctx.clone()));
    }
    json!({ "id": id }).to_string().as_str().into_js(ctx)
}

// ---- What the engine runs in a call ----

/// The state kept across a restart (spec 066): the keys `api.state` holds when `start` runs.
/// QuickJS's own `JSON.parse` reads it (a text that does not parse is no state, nor is a value
/// that is not an object), `Object.keys` order gives the keys, and QuickJS's `JSON.stringify` writes
/// each key and value: a script cannot rewrite either.
fn restore_state<'js>(ctx: &Ctx<'js>, instance: &Instance, state: &str) -> rquickjs::Result<()> {
    let text = if state.is_empty() { "{}" } else { state };
    let kept = match ctx.json_parse(text) {
        Ok(kept) => kept,
        Err(_) => {
            ctx.catch();
            return Ok(());
        }
    };
    let Some(object) = kept.as_object() else {
        return Ok(());
    };
    let mut pairs = Vec::new();
    for key in object.keys::<Atom>() {
        let key = key?;
        let value: Value = object.get(key.clone())?;
        let (Some(key), Some(value)) = (
            ctx.json_stringify(key.to_value()?)?,
            ctx.json_stringify(value)?,
        ) else {
            continue;
        };
        pairs.push((key.to_string()?, value.to_string()?));
    }
    instance.book().state_restore(&pairs);
    Ok(())
}

/// Runs what a call asks of the thin layer: the start, the callbacks of an event, the timers that
/// are due. The book's lock is taken for each choice and never held across a callback. Each kind
/// of call is a function of its own: the frame of the one that runs is all there is on the stack.
pub(super) fn run_op<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    entry: &Object<'js>,
    instance: &Instance,
    op: Op<'_>,
) -> rquickjs::Result<String> {
    match op {
        Op::Start {
            params,
            state,
            generation,
        } => {
            restore_state(ctx, instance, state)?;
            entry
                .get::<_, Function>("start")?
                .call((instance.handle, generation, params))
        }
        Op::Event { kind: 1, a, b, c } => equipment_event(cx, entry, instance, &a, &b, c),
        Op::Event { kind: 2, b, c, .. } => zone_event(ctx, cx, entry, instance, b, c),
        Op::Event { kind: 3, a, b, c } => motion_event(cx, entry, instance, &a, b, c),
        Op::Event { .. } => Ok(String::new()),
        Op::Tick => tick(ctx, cx, entry, instance),
    }
}

fn failed(cx: &CallCx<'_>) -> bool {
    cx.out.borrow().fail.is_some()
}

#[inline(never)]
fn equipment_event<'js>(
    cx: &CallCx<'_>,
    entry: &Object<'js>,
    instance: &Instance,
    equipment: &Arg,
    alias: &Arg,
    value: Arg,
) -> rquickjs::Result<String> {
    let (Arg::Text(equipment), Arg::Text(alias)) = (equipment, alias) else {
        return Ok(String::new());
    };
    let call: Function = entry.get("call")?;
    let ids = instance
        .book()
        .equipment_callbacks(alias, equipment, &instance.slots);
    for id in ids {
        if failed(cx) {
            break;
        }
        call.call::<_, ()>((
            instance.handle,
            id,
            value.clone(),
            equipment.as_str(),
            false,
        ))?;
    }
    Ok(String::new())
}

#[inline(never)]
fn zone_event<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    entry: &Object<'js>,
    instance: &Instance,
    motion: Arg,
    luminosity: Arg,
) -> rquickjs::Result<String> {
    let call: Function = entry.get("call")?;
    let handlers = instance.book().zone_callbacks();
    for (alias, id) in handlers {
        if failed(cx) {
            break;
        }
        let value = match ZONE_ALIASES.get(usize::from(alias)) {
            Some(&"motion") => motion.clone(),
            Some(&"luminosity") => luminosity.clone(),
            _ => instance
                .zone()
                .and_then(|zone| cx.host.zone_data(zone))
                .map_or(Arg::Null, |d| Arg::Number(f64::from(d.motion_sensors))),
        };
        call.call::<_, ()>((instance.handle, id, value, undefined(ctx), false))?;
    }
    Ok(String::new())
}

#[inline(never)]
fn motion_event<'js>(
    cx: &CallCx<'_>,
    entry: &Object<'js>,
    instance: &Instance,
    equipment: &Arg,
    value: Arg,
    was_active: Arg,
) -> rquickjs::Result<String> {
    let Arg::Text(equipment) = equipment else {
        return Ok(String::new());
    };
    let call: Function = entry.get("call")?;
    let handlers = instance.book().motion_callbacks();
    for id in handlers {
        if failed(cx) {
            break;
        }
        call.call::<_, ()>((
            instance.handle,
            id,
            value.clone(),
            equipment.as_str(),
            false,
            was_active.clone(),
        ))?;
    }
    Ok(String::new())
}

#[inline(never)]
fn tick<'js>(
    ctx: &Ctx<'js>,
    cx: &CallCx<'_>,
    entry: &Object<'js>,
    instance: &Instance,
) -> rquickjs::Result<String> {
    let call: Function = entry.get("call")?;
    let ids = instance.book().timer_ids();
    for id in ids {
        if failed(cx) {
            break;
        }
        let due = {
            let mut book = instance.book();
            book.fire(id, cx.mono, cx.wall, &|ms| cx.host.utc_offset_seconds(ms))
        };
        if let Some(drop) = due {
            call.call::<_, ()>((instance.handle, id, undefined(ctx), undefined(ctx), drop))?;
        }
    }
    Ok(String::new())
}
