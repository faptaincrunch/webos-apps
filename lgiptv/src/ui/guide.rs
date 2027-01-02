//! Guia completo: prévia do canal, linha do tempo, busca de canais, grupos e categorias.
use super::multi::number;
use super::*;
use crate::catalog::{Chan, Kind, toggle_hidden};
use crate::dl::SCREEN;
use crate::epg::now_next;
use crate::images::Size;
use crate::library as lib;
use crate::media::Open;
use crate::util::{fold, hm, now, span};

const ROWS: usize = 6;
const SPAN: i64 = 2 * 3600;
const BAR: [&str; 6] = ["Channels", "Search", "Options", "Multiview", "Now", "Home"];
const HOME: usize = 5;
/// The preview picture, which can be clicked like the buttons.
const PICTURE: usize = 6;
const NO_PICTURE: &str = "No picture on this channel.";

#[derive(Clone, PartialEq, Debug)]
enum Do {
    Mode(String),
    Fav,
    Move(isize),
    Group(String),
    NewGroup,
    Rename(String),
    Delete(String),
    FavCat(String),
    HideCat(String),
}
struct Panel {
    title: String,
    rows: Vec<(String, bool, Do)>,
    cur: usize,
}
enum Ask {
    Search,
    New,
    Rename(String),
}
struct Kbd {
    ask: Ask,
    text: String,
    y: usize,
    x: usize,
}
pub struct Guide {
    list: Vec<Chan>,
    pub cur: usize,
    /// 0 barra de ações, 1 lista
    pub y: usize,
    pub x: usize,
    off: i64,
    pub query: String,
    pub on: Option<Chan>,
    open: bool,
    state: String,
    tries: usize,
    /// After a drop, when to reopen the preview.
    wait: f64,
    epg_at: f64,
    panel: Option<Panel>,
    kbd: Option<Kbd>,
    num: (String, f64),
    /// First row while the pointer moves, so the list holds still under it.
    top: Option<usize>,
}
const PREVIEW: R = r(80.0, 56.0, 480.0, 270.0);

impl App {
    pub fn open_guide(&mut self) {
        if self.home.live.is_none() {
            return self.say("Wait for the channels to load.");
        }
        let mut g = Guide { list: vec![], cur: self.home.chan, y: 1, x: 0, off: 0, query: String::new(), on: None, open: false, state: String::new(), tries: 0, wait: 0.0, epg_at: self.t + 0.25, panel: None, kbd: None, num: Default::default(), top: None };
        g.fill(self);
        g.on = g.list.get(g.cur).cloned();
        self.pages.push(Page::Guide(Box::new(g)))
    }
    /// Endereços de um canal, na ordem de tentativa pelo formato escolhido em Ajustes.
    pub fn live_urls(&self, c: &Chan) -> Vec<String> {
        let Some(x) = &self.ctx else { return vec![] };
        let (h, t) = if c.url.is_empty() {
            (x.cfg.stream("live", &c.id, "m3u8"), x.cfg.stream("live", &c.id, "ts"))
        } else {
            // Lista M3U: a maioria dos painéis entrega o mesmo canal trocando a extensão.
            let (p, q) = c.url.split_once('?').map_or((c.url.as_str(), String::new()), |(p, q)| (p, format!("?{q}")));
            match p.strip_suffix(".m3u8") {
                Some(b) => (c.url.clone(), format!("{b}.ts{q}")),
                None => return vec![c.url.clone()],
            }
        };
        let ts = match crate::setup::format(&self.st) {
            0 => self.media.ts_first(),
            f => f == 2,
        };
        if ts { vec![t, h] } else { vec![h, t] }
    }
}
impl Guide {
    fn fill(&mut self, a: &App) {
        let Some(l) = &a.home.live else { return };
        let q = fold(self.query.trim());
        let keep = self.list.get(self.cur).map(|c| c.id.clone());
        self.list = a.home.chans.iter().map(|i| &l.chans[*i]).filter(|c| q.is_empty() || fold(&c.name).contains(&q)).cloned().collect();
        self.cur = keep.and_then(|k| self.list.iter().position(|c| c.id == k)).unwrap_or(self.cur.min(self.list.len().max(1) - 1));
        if self.list.is_empty() {
            self.y = 0
        }
        self.top = None;
        self.epg_at = a.t + 0.25
    }
    pub fn point(&mut self, y: usize, x: usize) -> bool {
        if let Some(k) = &mut self.kbd {
            let m = (k.y, k.x) != (y, x);
            (k.y, k.x) = (y, x);
            return m;
        }
        if let Some(p) = &mut self.panel {
            let m = p.cur != x;
            p.cur = x;
            return m;
        }
        let m;
        if y == 0 {
            m = (self.y, self.x) != (0, x);
            (self.y, self.x) = (0, x)
        } else {
            m = self.y == 0 || self.cur != x;
            self.top = Some(self.start());
            (self.y, self.cur) = (1, x)
        }
        m
    }
    pub fn suspend(&mut self, a: &mut App, on: bool) {
        if on {
            a.media.close(0)
        }
        self.open = on
    }
    /// Volta da tela cheia: o vídeo continua no mesmo decodificador.
    pub fn returned(&mut self, a: &mut App, c: Chan, alive: bool) {
        if let Some(i) = self.list.iter().position(|x| x.id == c.id) {
            self.cur = i
        }
        self.top = None;
        self.on = Some(c);
        self.open = alive;
        self.y = 1;
        self.tries = 0;
        self.state = if alive { "on" } else { "Loading…" }.into();
        if alive {
            a.media.place(0, PREVIEW)
        }
    }
    pub fn event(&mut self, a: &mut App, e: Ev) {
        match e {
            Ev::Loaded { .. } | Ev::Playing => self.state = "on".into(),
            Ev::Buffering(b) => self.state = if b { "Loading…" } else { "on" }.into(),
            // Transmissão que caiu depois de tocar: reabre no mesmo formato.
            Ev::Ended | Ev::Error(_) if self.state == "on" => {
                a.media.close(0);
                self.wait = a.t + 1.0;
                self.state = "Loading…".into();
                self.open = false
            }
            Ev::Error(_) | Ev::Ended => {
                a.media.close(0);
                self.tries += 1;
                self.open = false;
                if self.on.as_ref().is_none_or(|c| self.tries >= a.live_urls(c).len()) {
                    self.open = true;
                    self.state = NO_PICTURE.into()
                }
            }
            _ => return,
        }
        a.dirty = true
    }
    pub fn tick(&mut self, a: &mut App) {
        if !self.open
            && a.t >= self.wait
            && let Some(c) = &self.on
        {
            self.open = true;
            if let Some(u) = a.live_urls(c).get(self.tries) {
                self.state = "Loading…".into();
                a.media.open(0, &Open { url: u.clone(), start: 0.0, live: true, muted: false });
                a.media.place(0, PREVIEW);
                a.dirty = true
            }
        }
        a.fill_epg(&self.list, self.start(), ROWS, self.state == "Loading…");
        if self.epg_at > 0.0 && a.t >= self.epg_at {
            self.epg_at = 0.0;
            let s = self.start();
            for c in self.list.iter().skip(s).take(ROWS + 1) {
                a.ask_epg(c, false)
            }
        }
        if !self.num.0.is_empty() && a.t >= self.num.1 {
            self.commit(a)
        }
    }
    fn commit(&mut self, a: &mut App) {
        let n: usize = std::mem::take(&mut self.num.0).parse().unwrap_or(0);
        if n >= 1 && n <= self.list.len() {
            (self.cur, self.y) = (n - 1, 1);
            self.tune(a)
        } else {
            a.say(format!("There's no channel {n}. The list has {}.", self.list.len()))
        }
        self.epg_at = a.t + 0.25;
        a.dirty = true
    }
    fn tune(&mut self, a: &mut App) {
        let Some(c) = self.list.get(self.cur).cloned() else { return };
        a.media.close(0);
        self.on = Some(c);
        (self.open, self.tries, self.wait) = (false, 0, 0.0);
        self.state = "Loading…".into()
    }
    /// The preview is playing, or on its way.
    fn live(&self) -> bool {
        self.open && matches!(self.state.as_str(), "on" | "Loading…")
    }
    fn full(&mut self, a: &mut App) {
        let Some(c) = &self.on else { return };
        let i = self.list.iter().position(|x| x.id == c.id);
        let (list, i) = i.map_or((vec![c.clone()], 0), |i| (self.list.clone(), i));
        // Quem abre a tela cheia adota o vídeo que já está tocando.
        // One that is still opening keeps opening: starting over would only make it slower.
        a.adopt_live(list, i, self.live().then_some(self.state == "on"), self.tries)
    }
    fn start(&self) -> usize {
        self.top.unwrap_or_else(|| window(self.cur, self.list.len(), ROWS, 2)).min(self.list.len().saturating_sub(ROWS))
    }
    fn go(&mut self, a: &mut App, n: usize) {
        self.cur = n.min(self.list.len().max(1) - 1);
        self.epg_at = a.t + 0.25
    }
    pub fn key(&mut self, a: &mut App, k: Key) -> bool {
        if k != Key::Ok {
            self.top = None
        }
        if self.kbd.is_some() {
            self.kbd_key(a, k);
            return true;
        }
        if self.panel.is_some() {
            self.panel_key(a, k);
            return true;
        }
        if !self.num.0.is_empty() {
            match k {
                Key::Ok => {
                    self.commit(a);
                    return true;
                }
                Key::Back => {
                    self.num.0.clear();
                    return true;
                }
                Key::Digit(_) => {}
                _ => self.num.0.clear(),
            }
        }
        match (k, self.y) {
            (Key::Back, _) if !self.query.is_empty() => {
                self.query.clear();
                self.fill(a)
            }
            // Back to the channel that is on, full screen. The Home button leaves the guide.
            (Key::Back, _) if self.on.is_some() && self.state != NO_PICTURE => self.full(a),
            (Key::Ok, 0) if self.x == HOME => {
                a.open_tab(0);
                return false;
            }
            (Key::Back | Key::Stop, _) => {
                if let (Some(c), Some(l)) = (self.list.get(self.cur), a.home.live.clone())
                    && let Some(i) = a.home.chans.iter().position(|x| l.chans[*x].id == c.id)
                {
                    a.home.chan = i;
                    let m = a.home.mode.clone();
                    a.set_live(&m, true)
                }
                return false;
            }
            (Key::Up, 0) => {}
            (Key::Up, _) if self.cur == 0 => self.y = 0,
            (Key::Up, _) => self.go(a, self.cur - 1),
            (Key::Down, 0) if !self.list.is_empty() => self.y = 1,
            (Key::Down, 0) => {}
            // Past the last channel the list starts over. Up from the first one still reaches the buttons.
            (Key::Down | Key::ChDown, _) if self.cur + 1 >= self.list.len() => self.go(a, 0),
            (Key::Down, _) => self.go(a, self.cur + 1),
            (Key::ChUp, _) if self.cur == 0 => self.go(a, self.list.len()),
            (Key::ChUp, _) => self.go(a, self.cur.saturating_sub(ROWS)),
            (Key::ChDown, _) => self.go(a, self.cur + ROWS),
            (Key::Left, 0) => self.x = self.x.saturating_sub(1),
            (Key::Right, 0) => self.x = (self.x + 1).min(BAR.len() - 1),
            // Na lista, as setas laterais andam na linha do tempo.
            (Key::Left, _) if self.off > -6 * 3600 => self.off -= 3600,
            (Key::Right, _) if self.off < 24 * 3600 => self.off += 3600,
            (Key::Red, _) => self.act(a, Do::Fav),
            (Key::Green, _) => self.options(a),
            (Key::Yellow, _) => self.off = 0,
            (Key::Blue, _) => self.bar(a, 3),
            (Key::Digit(n), _) if self.num.0.len() < 4 && (n > 0 || !self.num.0.is_empty()) => {
                self.num.0.push((b'0' + n) as char);
                self.num.1 = a.t + 2.0
            }
            (Key::Ok, 0) => self.bar(a, self.x),
            (Key::Ok | Key::Play, _) => {
                let same = self.on.as_ref().map(|c| &c.id) == self.list.get(self.cur).map(|c| &c.id);
                if !(same && self.live()) {
                    // Not the picture in the preview: full screen opens this channel itself.
                    let Some(c) = self.list.get(self.cur).cloned() else { return true };
                    self.on = Some(c);
                    (self.open, self.tries) = (false, 0);
                    self.state = "Loading…".into()
                }
                self.full(a)
            }
            _ => {}
        }
        true
    }
    fn bar(&mut self, a: &mut App, i: usize) {
        match i {
            0 => {
                a.live_menu();
                let rows: Vec<_> = a.home.menu.iter().map(|m| (m.name.clone(), m.id == a.home.mode, Do::Mode(m.id.clone()))).collect();
                let cur = rows.iter().position(|r| r.1).unwrap_or(0);
                self.panel = Some(Panel { title: "Channels".into(), rows, cur })
            }
            1 => self.kbd = Some(Kbd { ask: Ask::Search, text: self.query.clone(), y: 0, x: 0 }),
            2 => self.options(a),
            3 => {
                a.media.close(0);
                self.open = false;
                a.home.chan = self.cur.min(a.home.chans.len().max(1) - 1);
                a.open_multi()
            }
            4 => self.off = 0,
            _ => self.full(a),
        }
    }
    fn options(&mut self, a: &App) {
        let Some(c) = self.list.get(self.cur) else { return };
        let favs = lib::fav_ids(&a.st);
        let fav = favs.contains(&c.id);
        let mut rows = vec![(if fav { "Remove from favorites" } else { "Add to favorites" }.to_string(), fav, Do::Fav)];
        if fav && favs.len() > 1 {
            rows.push(("Move up in favorites".into(), false, Do::Move(-1)));
            rows.push(("Move down in favorites".into(), false, Do::Move(1)))
        }
        for g in lib::groups(&a.st) {
            rows.push((format!("Group: {}", g.name), g.chans.contains(&c.id), Do::Group(g.id)))
        }
        rows.push(("New group…".into(), false, Do::NewGroup));
        if let Some(g) = a.home.mode.strip_prefix("group:") {
            rows.push(("Rename this group…".into(), false, Do::Rename(g.into())));
            rows.push(("Delete this group".into(), false, Do::Delete(g.into())))
        }
        if let Some(k) = a.home.live.as_ref().and_then(|l| l.cats.iter().find(|k| k.id == c.cat)) {
            let on = lib::fav_cats(&a.st, Kind::Live).contains(&k.id);
            rows.push((format!("{} category {}", if on { "Unfavorite" } else { "Favorite" }, k.name), on, Do::FavCat(k.id.clone())));
            rows.push((format!("Hide category {}", k.name), false, Do::HideCat(k.id.clone())))
        }
        let cur = self.panel.as_ref().map_or(0, |p| p.cur.min(rows.len() - 1));
        self.panel = Some(Panel { title: c.title().into(), rows, cur })
    }
    fn act(&mut self, a: &mut App, x: Do) {
        let id = self.list.get(self.cur).map(|c| c.id.clone()).unwrap_or_default();
        let mut stay = true;
        match x {
            Do::Mode(m) => {
                a.set_live(&m, false);
                self.query.clear();
                self.cur = 0;
                stay = false
            }
            Do::Fav => {
                let on = lib::toggle_fav(&a.st, &id);
                a.say(if on { "Channel added to favorites" } else { "Channel removed from favorites" })
            }
            Do::Move(d) => {
                lib::move_fav(&a.st, &id, d);
            }
            Do::Group(g) => {
                lib::toggle_in_group(&a.st, &g, &id);
            }
            Do::NewGroup => {
                self.kbd = Some(Kbd { ask: Ask::New, text: String::new(), y: 0, x: 0 });
                stay = false
            }
            Do::Rename(g) => {
                let n = lib::groups(&a.st).into_iter().find(|x| x.id == g).map_or(String::new(), |g| g.name.to_uppercase());
                self.kbd = Some(Kbd { ask: Ask::Rename(g), text: n, y: 0, x: 0 });
                stay = false
            }
            Do::Delete(g) => {
                lib::delete_group(&a.st, &g);
                a.set_live("all", false);
                a.say("Group deleted. Its channels are still in the list.");
                stay = false
            }
            Do::FavCat(c) => {
                lib::toggle_fav_cat(&a.st, Kind::Live, &c);
            }
            Do::HideCat(c) => {
                toggle_hidden(&a.st, Kind::Live, &c);
                a.say("Category hidden.");
                stay = false
            }
        }
        a.live_menu();
        let m = a.home.mode.clone();
        a.set_live(&m, true);
        self.fill(a);
        let had = self.panel.is_some();
        if stay && had && !self.list.is_empty() { self.options(a) } else { self.panel = None }
    }
    fn panel_key(&mut self, a: &mut App, k: Key) {
        let Some(p) = &mut self.panel else { return };
        match k {
            Key::Up => p.cur = p.cur.saturating_sub(1),
            Key::Down => p.cur = (p.cur + 1).min(p.rows.len().max(1) - 1),
            Key::ChUp => p.cur = p.cur.saturating_sub(9),
            Key::ChDown => p.cur = (p.cur + 9).min(p.rows.len().max(1) - 1),
            Key::Back | Key::Right | Key::Green => self.panel = None,
            Key::Ok => {
                let x = p.rows[p.cur].2.clone();
                self.act(a, x)
            }
            _ => {}
        }
    }
    fn kbd_key(&mut self, a: &mut App, k: Key) {
        let Some(b) = &mut self.kbd else { return };
        let n = |y: usize| if y < 3 { 13 } else { 2 };
        match k {
            Key::Up => b.y = b.y.saturating_sub(1),
            Key::Down => b.y = (b.y + 1).min(3),
            Key::Left => b.x = b.x.saturating_sub(1),
            Key::Right => b.x += 1,
            Key::Digit(d) => b.text.push((b'0' + d) as char),
            Key::Back => {
                self.kbd = None;
                return;
            }
            Key::Ok if b.y < 3 => kb_type(&mut b.text, b.y, b.x),
            Key::Ok => {
                let b = self.kbd.take().unwrap();
                if b.x == 0 {
                    self.finish(a, b)
                }
                return;
            }
            _ => {}
        }
        b.x = b.x.min(n(b.y) - 1)
    }
    fn finish(&mut self, a: &mut App, b: Kbd) {
        let name = {
            // Nomes de grupo ficam com inicial maiúscula.
            let mut up = true;
            b.text.trim().to_lowercase().chars().map(|c| { let r = if up { c.to_uppercase().collect::<String>() } else { c.to_string() }; up = c == ' '; r }).collect::<String>()
        };
        match b.ask {
            Ask::Search => {
                self.query = b.text;
                self.cur = 0;
                self.fill(a);
                self.y = !self.list.is_empty() as usize
            }
            _ if name.is_empty() => {}
            Ask::New => {
                let g = lib::new_group(&a.st, &name);
                if let Some(c) = self.list.get(self.cur) {
                    lib::toggle_in_group(&a.st, &g, &c.id);
                }
                a.live_menu();
                a.say(format!("Created group {name} with this channel"))
            }
            Ask::Rename(g) => {
                lib::rename_group(&a.st, &g, &name);
                a.live_menu()
            }
        }
    }
    pub fn draw(&mut self, a: &mut App, d: &mut Dl) {
        d.rect(SCREEN, 0.0, BG);
        let t = now();
        // prévia
        d.rect(PREVIEW.grow(3.0), 14.0, if self.y == 0 && self.x == PICTURE { WHITE } else { 0x313131ff });
        d.rect(PREVIEW, 12.0, 0x111111ff);
        // The picture itself is a button too, loading or not.
        d.hit(PREVIEW, 0, PICTURE);
        if self.state == "on" {
            d.hole(PREVIEW, 12.0)
        } else {
            d.text(&self.state, PREVIEW.x + 240.0, PREVIEW.mid(), 21.0, W::R, DIM, A::C, 440.0);
        }
        let on = self.on.clone();
        let sel = self.list.get(self.cur).cloned().or(on.clone());
        if let Some(c) = &sel {
            let g = a.epg_of(&c.id);
            let (cur, nx) = g.as_ref().map_or((None, None), |g| now_next(g, t));
            d.text(c.title(), 600.0, 76.0, 22.0, W::M, 0xff7194ff, A::L, 700.0);
            d.text(&cur.map_or("No guide information".into(), |p| p.title.clone()), 599.0, 120.0, 38.0, W::B, WHITE, A::L, 910.0);
            if let Some(p) = cur {
                d.text(&span(p.start, p.stop), 600.0, 160.0, 19.0, W::R, DIM, A::L, 200.0);
                meter(d, r(810.0, 158.0, 300.0, 5.0), (t - p.start) as f64 / (p.stop - p.start).max(1) as f64);
                d.para(&p.desc, 600.0, 194.0, 19.0, W::R, DIM, 910.0, 2, 27.0);
            }
            if let Some(n) = nx {
                d.text(&format!("Up next · {} · {}", hm(n.start), n.title), 600.0, 246.0, 19.0, W::R, 0xb4b4b4ff, A::L, 910.0);
            }
        }
        d.text(&hm(t), 1520.0, 76.0, 22.0, W::M, WHITE, A::R, 100.0);
        let mut x = 600.0;
        for (i, l) in BAR.iter().enumerate() {
            let f = self.y == 0 && self.x == i && self.panel.is_none();
            let b = r(x, 270.0, btn_w(d, l, false), 56.0);
            btn(d, b, l, None, f, Look::Plain);
            d.hit(b, 0, i);
            x += b.w + 14.0
        }
        // linha do tempo
        let t0 = (t / 1800) * 1800 + self.off;
        let (sx, sw) = (440.0, 1080.0);
        let px = |s: i64| sx + sw * (s - t0) as f32 / SPAN as f32;
        for i in 0..SPAN / 1800 {
            d.text(&hm(t0 + 1800 * i), px(t0 + 1800 * i) + 14.0, 356.0, 23.0, W::M, 0xb4b4b4ff, A::L, 170.0);
        }
        let label = if self.query.is_empty() { a.home.menu.iter().find(|m| m.id == a.home.mode).map_or("Channels".into(), |m| m.name.clone()) } else { format!("Search: {}", self.query) };
        d.text(&label, 80.0, 358.0, 20.0, W::B, WHITE, A::L, 340.0);
        let start = self.start();
        // Agora: marca na régua. Uma linha até embaixo cortaria os nomes dos programas.
        if t >= t0 && t < t0 + SPAN {
            d.rect(r(px(t) - 6.0, 371.0, 12.0, 5.0), 2.5, PINK)
        }
        for j in 0..ROWS.min(self.list.len()) {
            let i = start + j;
            let c = self.list[i].clone();
            let y = 382.0 + 80.0 * j as f32;
            let f = self.y == 1 && i == self.cur && self.panel.is_none();
            let b = r(80.0, y, 346.0, 72.0);
            let here = on.as_ref().is_some_and(|o| o.id == c.id);
            let col = line(d, b, f, here);
            d.text(&(i + 1).to_string(), b.x + 26.0, b.mid(), 18.0, W::R, col, A::C, 46.0);
            let u = a.ctx.as_ref().map_or(String::new(), |x| x.cfg.abs(&c.icon));
            let mut nx = b.x + 54.0;
            if let Ok(t) = a.imgs.get(&u, Size::Logo) {
                d.contain(r(b.x + 52.0, b.y + 12.0, 64.0, 48.0), t, WHITE);
                nx += 74.0
            }
            // Long names take two smaller lines instead of being cut short.
            let nw = b.right() - nx - 10.0;
            if d.f.wrap(c.title(), 26.0, W::M, 0.0, nw, 2).len() > 1 {
                let two = d.f.wrap(c.title(), 22.0, W::M, 0.0, nw, 2).len() > 1;
                d.para(c.title(), nx, b.mid() - if two { 13.0 } else { 0.0 }, 22.0, W::M, col, nw, 2, 26.0);
            } else {
                d.text(c.title(), nx, b.mid(), 26.0, W::M, col, A::L, nw);
            }
            d.hit(b, 1, i);
            let g = a.epg_of(&c.id);
            d.clip(Some(r(sx, y, sw, 72.0)));
            d.hit(r(sx, y, sw, 72.0), 1, i);
            // O fundo vai sempre de ponta a ponta: falha na programação não vira buraco.
            d.rect(r(sx, y, sw, 72.0), 10.0, if f { 0x2b131dff } else { 0x171717ff });
            match g.as_ref().filter(|g| !g.is_empty()) {
                None => {
                    d.text(if g.is_some() { "No guide information" } else { "Loading…" }, sx + 14.0, y + 36.0, 23.0, W::R, 0x888888ff, A::L, 400.0);
                }
                Some(g) => {
                    for p in g.iter().filter(|p| p.stop > t0 && p.start < t0 + SPAN) {
                        let (x0, x1) = (px(p.start.max(t0)), px(p.stop.min(t0 + SPAN)));
                        let gap = if p.stop >= t0 + SPAN { 0.0 } else { 4.0 };
                        let q = r(x0, y, (x1 - x0 - gap).max(2.0), 72.0);
                        let live = p.start <= t && p.stop > t;
                        // Gray, except the selected row: its red goes along wherever the list or the time scrolls.
                        let shade = match (live, p.stop <= t) {
                            (true, _) => [0x303030ff, 0x5c2339ff],
                            (_, true) => [0x151515ff, 0x241119ff],
                            _ => [0x1f1f1fff, 0x3b1828ff],
                        };
                        d.rect(q, 10.0, shade[f as usize]);
                        if live {
                            d.rect(r(q.x + 6.0, q.bottom() - 4.0, (q.w - 12.0) * ((t - p.start.max(t0)) as f32 / (p.stop.min(t0 + SPAN) - p.start.max(t0)).max(1) as f32), 4.0), 2.0, if here || f { PINK } else { 0x9a9a9aff })
                        }
                        let tc = if p.stop <= t { 0x888888ff } else { WHITE };
                        d.text(&p.title, q.x + 14.0, y + 25.0, 25.0, W::M, tc, A::L, q.w - 24.0);
                        d.text(&span(p.start, p.stop), q.x + 14.0, y + 52.0, 19.0, W::R, 0xcbcbcbff, A::L, q.w - 24.0);
                    }
                }
            }
            d.clip(None)
        }
        if self.list.is_empty() {
            d.text(if self.query.is_empty() { "No channels in this list. Open Channels to choose another." } else { "No channels found. Press Back to clear the search." }, 80.0, 420.0, 22.0, W::R, DIM, A::L, 1200.0);
        }
        d.text(&format!("{} / {}", (self.cur + 1).min(self.list.len()), self.list.len()), 1520.0, 876.0, 20.0, W::R, 0xb4b4b4ff, A::R, 200.0);
        d.text("OK: watch  ·  Back: return to channel  ·  Left/Right: time  ·  Red: favorite", 80.0, 876.0, 20.0, W::R, 0xb4b4b4ff, A::L, 1200.0);
        if let Some(p) = &self.panel {
            d.hits.clear();
            d.rect(SCREEN, 0.0, 0x040404b3);
            d.rect(r(0.0, 0.0, 690.0, 900.0), 0.0, 0x111111ff);
            d.text(&p.title, 42.0, 64.0, 30.0, W::B, WHITE, A::L, 600.0);
            let s = window(p.cur, p.rows.len(), 9, 4);
            for (j, (n, on, _)) in p.rows.iter().enumerate().skip(s).take(9) {
                let b = r(42.0, 113.0 + 79.0 * (j - s) as f32, 606.0, 67.0);
                let c = line(d, b, j == p.cur, *on);
                d.text(n, b.x + 22.0, b.mid(), 22.0, W::M, c, A::L, 520.0);
                if *on {
                    d.icon("check", b.right() - 34.0, b.mid(), 22.0, c)
                }
                d.hit(b, 2, j)
            }
            d.text(&format!("{} / {}  ·  OK to choose  ·  Back to close", p.cur + 1, p.rows.len()), 42.0, 855.0, 18.0, W::R, 0xdbdbdbff, A::L, 600.0);
        }
        if let Some(k) = &self.kbd {
            ask_draw(d, match k.ask { Ask::Search => "Find channel", Ask::New => "New group", _ => "Rename group" }, &k.text, k.y, k.x)
        }
        if !self.num.0.is_empty() {
            let n = self.num.0.parse::<usize>().unwrap_or(0);
            number(d, &self.num.0, self.list.get(n.wrapping_sub(1)).map_or("", |c| c.title()))
        }
    }
}
/// Caixa de texto com teclado, por cima da tela atual.
pub fn ask_draw(d: &mut Dl, title: &str, text: &str, y: usize, x: usize) {
    d.hits.clear();
    d.rect(SCREEN, 0.0, 0x040404cc);
    let b = r(250.0, 180.0, 1100.0, 520.0);
    d.bordered(b, 18.0, 0x161616ff, 1.0, 0x313131ff);
    d.text(title, 290.0, 235.0, 34.0, W::B, WHITE, A::L, 900.0);
    kb_draw(d, 290.0, 280.0, 1020.0, text, "Type a name", 0, (y < 3).then_some((y, x)));
    for (i, l) in ["Done", "Cancel"].iter().enumerate() {
        let q = r(290.0 + 200.0 * i as f32, 590.0, 180.0, 64.0);
        btn(d, q, l, None, y == 3 && x == i, if i == 0 { Look::Main } else { Look::Plain });
        d.hit(q, 3, i)
    }
}
