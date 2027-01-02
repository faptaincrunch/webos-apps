//! O aplicativo inteiro pelas teclas, com servidor e player simulados.
use super::player::{F, State};
use super::*;
use crate::library as lib;
use crate::media::Sim;
use crate::store::{Store, temp};
use crate::util::{J, now};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn b64(s: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    s.as_bytes().chunks(3).map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(|i| if i > c.len() { '=' } else { T[(n >> (18 - 6 * i) & 63) as usize] as char }).collect::<String>() }).collect()
}
fn api(p: &str) -> Value {
    let q = |k: &str| p.split(['?', '&']).find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or("").to_string();
    let cats = |n: &str| Value::Array((1..=12).map(|i| json!({"category_id": i.to_string(), "category_name": format!("{n} {i}")})).collect());
    let of = |v: Vec<Value>| { let c = q("category_id"); Value::Array(v.into_iter().filter(|x| c.is_empty() || x.s("category_id") == c).collect()) };
    let epg = |a: i64, b: i64| { let t = now() / 1800 * 1800; json!({"epg_listings": (a..b).map(|i| json!({"title": b64(&format!("Programa {i}")), "description": "", "start_timestamp": (t + i * 1800).to_string(), "stop_timestamp": (t + i * 1800 + 1800).to_string(), "has_archive": (i < 0) as i32})).collect::<Vec<_>>()}) };
    match q("action").as_str() {
        "" => json!({"user_info": {"auth": 1, "status": "Active"}, "server_info": {}}),
        "get_vod_categories" => cats("Filmes"),
        "get_series_categories" => cats("Séries"),
        "get_live_categories" => cats("Canais"),
        "get_vod_streams" => of((1..=240).map(|i| json!({"stream_id": i, "name": match i { 5 => "Loki [L]".into(), 6 => "Loki (2021)".to_string(), 7 => "Loki Legendado".into(), _ => format!("Filme {i}") }, "category_id": (i % 12 + 1).to_string(), "container_extension": "mp4"})).collect()),
        "get_series" => of((1..=60).map(|i| json!({"series_id": i, "name": if i == 24 { "Mar Aberto".into() } else { format!("Série {i}") }, "category_id": (i % 12 + 1).to_string()})).collect()),
        "get_live_streams" => of((1..=60).map(|i| json!({"stream_id": i, "name": format!("Canal {i}"), "category_id": (i % 12 + 1).to_string(), "tv_archive": (i % 3 == 0) as i32, "tv_archive_duration": 7})).collect()),
        "get_vod_info" => json!({"info": {"plot": "x", "duration_secs": 5400}, "movie_data": {"container_extension": "mp4"}}),
        "get_series_info" => { let mut m = serde_json::Map::new(); for s in [1, 10, 2, 9, 3, 4, 5, 6, 7, 8, 11, 12, 13] { m.insert(s.to_string(), Value::Array([2, 1, 10, 3].iter().map(|e| json!({"id": (s * 100 + e).to_string(), "episode_num": e, "title": format!("Alto-mar {e}"), "container_extension": "mp4"})).collect())); } json!({"info": {"name": "Mar Aberto"}, "episodes": m}) }
        "get_short_epg" => epg(0, 6),
        "get_simple_data_table" => epg(-96, 6),
        _ => json!([]),
    }
}
struct T {
    a: App,
    t: f64,
    d: Dl,
    down: Arc<AtomicBool>,
}
fn boot(st: Store, down: Arc<AtomicBool>, url: &str) -> T {
    if !url.is_empty() && crate::config::active(&st).is_none() {
        let p = crate::config::profile("Teste", url, "u", "s");
        st.set("iptv_active_profile", json!(p.s("id")));
        st.set("iptv_profiles", json!([p]))
    }
    let mut d = Dl::new();
    d.said = Some(vec![]);
    T { a: App::new(st, Box::new(Sim::new(1430.0)), Arc::new(|| {}), Some("http://127.0.0.1:1".into())), t: 0.0, d, down }
}
fn start() -> T {
    let down = Arc::new(AtomicBool::new(false));
    let f = down.clone();
    let url = crate::net::fake(move |p, _| if f.load(Ordering::Relaxed) { (503, String::new()) } else if p.contains("player_api") { (200, api(p).to_string()) } else { (404, String::new()) });
    boot(temp(), down, &url)
}
impl T {
    fn step(&mut self, dt: f64) {
        self.t += dt;
        self.a.tick(self.t);
        self.see();
    }
    fn see(&mut self) -> String {
        self.d.said = Some(vec![]);
        self.d.begin(1.0);
        self.a.draw(&mut self.d);
        self.d.said.as_ref().unwrap().iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join("|")
    }
    /// Avança o relógio devagar até a condição valer (as respostas vêm de outra thread).
    fn until(&mut self, what: &str, f: impl Fn(&App) -> bool) {
        for _ in 0..600 {
            if f(&self.a) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
            self.step(0.02)
        }
        panic!("não aconteceu: {what}; tela: {}", self.see())
    }
    fn k(&mut self, l: &[Key]) {
        for k in l {
            self.a.key(*k, false);
            self.step(0.05)
        }
    }
    fn wait(&mut self, s: f64) {
        for _ in 0..(s / 0.1) as usize {
            self.step(0.1)
        }
    }
    fn det(&self) -> &super::detail::Detail {
        match self.a.pages.last() {
            Some(Page::Detail(d)) => d,
            _ => panic!("sem detalhes"),
        }
    }
    fn pl(&self) -> &super::player::Player {
        self.a.player.as_ref().expect("sem player")
    }
    fn open_show(&mut self) {
        self.a.link(r#"{"action":"play_series","series_id":"24","title":"Mar Aberto"}"#);
        self.until("episódios", |a| matches!(a.pages.last(), Some(Page::Detail(d)) if d.series.is_some()))
    }
    fn play_t9e2(&mut self) {
        self.open_show();
        self.k(&[Key::Down; 8]);
        assert_eq!(self.det().si, 8);
        self.k(&[Key::Right, Key::Down, Key::Ok]);
        self.until("vídeo", |a| a.player.as_ref().is_some_and(|p| p.state == State::Playing));
        assert_eq!((self.pl().m.season, self.pl().m.episode), (9, 2));
    }
}
use Key::*;

#[test]
fn sem_perfil_vai_para_ajustes_com_qr() {
    let mut t = boot(temp(), Default::default(), "");
    t.step(0.1);
    assert_eq!(t.a.home.tab, 0);
    t.a.open_tab(6);
    t.step(0.1);
    t.step(0.1);
    let s = t.a.setup.as_ref().unwrap().as_ref().expect("servidor do celular").url.clone();
    assert!(s.starts_with("http://"));
    assert!(t.see().contains("Stream format"), "{}", t.see());
    t.k(&[Back]);
    assert!(t.a.setup.is_none(), "o servidor fecha ao sair de Ajustes");
}
#[test]
fn t9e2_retoma_no_mesmo_ponto() {
    let mut t = start();
    t.play_t9e2();
    t.wait(100.0);
    let at = t.pl().pos;
    assert!(at > 95.0);
    t.k(&[Ok]); // mostra os controles
    t.k(&[Back, Back]);
    assert!(t.a.player.is_none());
    assert_eq!((t.det().si, t.det().ei), (8, 1), "foco volta ao episódio");
    let e = lib::progress(&t.a.st, "e:902").unwrap();
    assert!((e.n("pos") - at).abs() < 2.0, "{e}");
    // fecha e abre de novo
    let st = t.a.st.clone();
    t.a.exit();
    let mut u = boot(st, t.down.clone(), "");
    u.step(0.1);
    assert_eq!(u.a.home.cw.len(), 1);
    u.k(&[Ok]);
    u.until("retomada", |a| a.player.as_ref().is_some_and(|p| p.state == State::Playing));
    assert!((u.pl().pos - at).abs() < 6.0, "{}", u.pl().pos);
    assert_eq!(u.pl().m.id, "902");
}
#[test]
fn rolagem_na_barra_de_tempo() {
    let mut t = start();
    t.play_t9e2();
    t.wait(20.0);
    t.k(&[Ok, Up]);
    assert_eq!(t.pl().focus, F::Bar);
    let p0 = t.pl().pos;
    t.k(&[Right]);
    let one = t.pl().scrub.unwrap() - p0;
    assert!((9.0..12.0).contains(&one), "{one}");
    for _ in 0..20 {
        t.a.key(Right, true);
        t.step(0.1)
    }
    let far = t.pl().scrub.unwrap();
    assert!(far - p0 > 400.0, "segurar acelera: {far}");
    assert!(t.pl().pos < p0 + 5.0, "o vídeo não anda antes do OK");
    assert!(t.see().contains(&crate::util::clock(far)));
    // Voltar desiste
    t.k(&[Back]);
    assert!(t.pl().scrub.is_none() && t.a.player.is_some());
    assert!(t.pl().pos < p0 + 8.0);
    // OK confirma
    t.k(&[Right, Ok]);
    t.wait(1.0);
    assert!((t.pl().pos - p0 - 10.0).abs() < 8.0);
    assert!(!t.see().contains("Skips"), "ícones removidos a pedido");
}
#[test]
fn pular_na_mao_ensina_a_abertura() {
    let mut t = start();
    t.play_t9e2();
    t.wait(10.0);
    let from = t.pl().pos;
    t.k(&[Fwd, Fwd, Fwd]);
    let to = t.pl().shown();
    t.wait(8.0);
    assert!(t.pl().segs.is_empty(), "ainda não assistiu 12 s");
    t.wait(8.0);
    let s = t.pl().segs.clone();
    assert!(s.len() == 1 && (s[0].end - to).abs() < 1.0 && s[0].src == "aprendida", "{from} {to} {s:?}");
    // o próximo episódio já oferece o botão; usá-lo confirma a abertura
    t.k(&[ChUp]);
    t.until("próximo", |a| a.player.as_ref().is_some_and(|p| p.m.episode != 2 && p.state == State::Playing && !p.segs.is_empty()));
    t.k(&[Info]);
    assert!(t.see().contains("Skip intro"));
    assert!(t.pl().segs[0].manual_only);
    t.a.skip_now(0, false);
    t.wait(1.0);
    assert!((t.pl().pos - to).abs() < 4.0);
    assert_eq!(crate::skip::learned(&t.a.st, &t.pl().m.clone(), 0).unwrap().2, 2);
}
#[test]
fn pedido_embrulhado_na_partida() {
    let mut t = start();
    t.a.link(r#"{"event":"launch","reason":"undefined","interfaceVersion":2,"parameters":{"action":"open_live"},"@system_native_app":true}"#);
    assert_eq!(t.a.home.tab, 1);
    t.a.link(r#"{"event":"launch","parameters":{"action":"home"},"@system_native_app":true}"#);
    assert_eq!(t.a.home.tab, 0);
}
#[test]
fn salto_nao_salva_ponto_antigo_nem_zero() {
    let mut t = start();
    t.play_t9e2();
    t.wait(30.0);
    t.k(&[Fwd, Fwd, Fwd]);
    let to = t.pl().shown();
    assert!(to > 115.0);
    t.k(&[Stop]);
    assert!((lib::progress(&t.a.st, "e:902").unwrap().n("pos") - to).abs() < 2.0);
    assert_eq!(t.a.media.history().iter().filter(|l| l.starts_with("seek")).count(), 0, "três toques não viram três saltos");
    // reabre e desmonta antes de o vídeo carregar: o ponto continua
    t.k(&[Ok]);
    t.a.suspend();
    t.a.player_event(0, Ev::Time(0.0));
    assert!(lib::progress(&t.a.st, "e:902").unwrap().n("pos") > 100.0);
    t.a.resume();
    t.wait(2.0);
    assert!((t.pl().pos - to).abs() < 5.0, "{} {to}", t.pl().pos);
}
#[test]
fn fim_do_episodio_abre_o_proximo() {
    let mut t = start();
    t.play_t9e2();
    t.a.media.seek(0, 1429.0);
    t.wait(0.3);
    t.wait(2.0);
    assert_eq!(t.pl().state, State::Ended);
    assert!(t.see().contains("Next episode in"));
    let e = lib::progress(&t.a.st, "e:903").expect("a seguir");
    assert!(e.on("upNext"));
    t.wait(9.0);
    assert_eq!((t.pl().m.season, t.pl().m.episode), (9, 3));
    // último da temporada passa para a seguinte, e Anterior volta
    t.until("vídeo", |a| a.player.as_ref().is_some_and(|p| p.state == State::Playing));
    t.k(&[ChDown]);
    t.wait(1.0);
    t.k(&[ChDown]);
    t.wait(1.0);
    assert_eq!((t.pl().m.season, t.pl().m.episode), (10, 1));
    t.k(&[ChUp]);
    t.wait(1.0);
    assert_eq!((t.pl().m.season, t.pl().m.episode), (9, 10));
}
#[test]
fn sem_automatico_mostra_o_cartao() {
    let mut t = start();
    crate::skip::set_pref(&t.a.st, "autoNext", false);
    t.play_t9e2();
    t.a.media.seek(0, 1429.0);
    t.wait(0.3);
    t.wait(1.2);
    assert!(t.see().contains("Watch now"));
    t.wait(4.0);
    assert!(!t.see().contains("Watch now"));
    assert_eq!(t.pl().m.episode, 2);
    t.wait(4.0);
    t.k(&[Up]);
    assert!(t.see().contains("Choose episode"));
    t.k(&[Right, Ok]);
    t.until("lista", |a| a.player.is_none() && matches!(a.pages.last(), Some(Page::Detail(d)) if d.series.is_some()));
    assert_eq!((t.det().si, t.det().ei), (8, 2));
}
#[test]
fn pular_abertura_manual_e_automatico() {
    let mut t = start();
    t.play_t9e2();
    let m = t.pl().m.clone();
    crate::skip::set_fix(&t.a.st, &m, 0, "start", 60.0, true);
    crate::skip::set_fix(&t.a.st, &m, 0, "end", 150.0, true);
    t.k(&[Stop, Ok]);
    t.until("vídeo", |a| a.player.as_ref().is_some_and(|p| p.state == State::Playing));
    t.wait(62.0);
    assert!(t.see().contains("Skip intro"));
    t.k(&[Ok]);
    t.wait(1.0);
    assert!((t.pl().pos - 150.0).abs() < 4.0);
    assert!(!t.see().contains("Skip intro"));
    t.k(&[Stop]);
    lib::remove_progress(&t.a.st, &lib::progress(&t.a.st, "e:902").unwrap());
    crate::skip::set_pref(&t.a.st, "autoIntro", true);
    t.k(&[Ok]);
    t.wait(63.0);
    assert!(t.pl().pos >= 150.0, "{}", t.pl().pos);
}
#[test]
fn categorias_painel_e_foco() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(2);
    t.until("filmes", |a| !a.home.items.is_empty());
    let first = t.a.home.cats[0].id.clone();
    // abre pelo nome, passa de nove categorias, escolhe
    (t.a.home.y, t.a.home.x) = (1, 1);
    t.k(&[Ok]);
    assert!(t.a.home.drawer.is_some());
    t.k(&[Back]);
    assert_eq!((t.a.home.y, t.a.home.x), (1, 1), "Voltar devolve o foco ao nome");
    t.k(&[Right, Right, Ok, Back]);
    assert_eq!((t.a.home.y, t.a.home.x), (1, 3), "e a Todas as categorias");
    t.k(&[Ok]);
    t.k(&[Down; 10]);
    t.k(&[Ok]);
    assert_ne!(t.a.home.cats[t.a.home.cat].id, first);
    t.until("categoria", |a| !a.home.items.is_empty() && a.home.drawer.is_none());
    assert!(t.a.home.y >= 2 && t.a.home.x == 0, "vai ao primeiro título");
    // desce além da primeira tela, abre e volta ao mesmo lugar
    t.k(&[Down, Down, Down, Right]);
    let at = (t.a.home.y, t.a.home.x);
    t.k(&[Ok]);
    assert!(matches!(t.a.pages.last(), Some(Page::Detail(_))));
    t.k(&[Back]);
    assert_eq!((t.a.home.y, t.a.home.x), at);
}
#[test]
fn trocas_rapidas_nao_perdem_foco() {
    let mut t = start();
    for i in 0..60 {
        t.a.open_tab([2, 3, 1, 5, 4, 0][i % 6]);
        for k in [Down, Down, Right, Right, Left, Up, Down] {
            t.a.key(k, true);
            t.step(0.01)
        }
        let h = &t.a.home;
        if h.tab != 1 && h.drawer.is_none() {
            assert!(h.y == 0 || t.a.home_cols(h.y) > h.x, "aba {} y {} x {}", h.tab, h.y, h.x)
        }
    }
    t.a.open_tab(3);
    t.until("séries", |a| a.home.items.iter().all(|i| i.kind == crate::catalog::Kind::Series) && !a.home.items.is_empty());
}
#[test]
fn busca_exclui_edicoes_legendadas() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(5);
    t.until("índice", |a| a.home.index.is_some());
    for c in "LOKI".chars() {
        let (y, x) = KB.iter().enumerate().find_map(|(y, r)| r.find(c).map(|x| (y, x))).unwrap();
        (t.a.home.y, t.a.home.x) = (y + 1, x);
        t.k(&[Ok])
    }
    t.until("resultado", |a| !a.home.items.is_empty());
    t.wait(0.5);
    assert_eq!(t.a.home.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Loki (2021)"]);
}
#[test]
fn ao_vivo_favoritos_guia_e_multiview() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    assert_eq!(t.a.home.chans.len(), 60, "sem favoritos abre Todos os canais");
    t.k(&[Down, Down]);
    let c = t.a.cur_chan().unwrap().name.clone();
    t.k(&[Red]);
    t.a.open_tab(0);
    t.a.open_tab(1);
    t.until("favoritos", |a| a.home.mode == "favs" && a.home.chans.len() == 1);
    assert_eq!(t.a.cur_chan().unwrap().name, c);
    t.a.set_live("all", false);
    // Formato do canal: automático segue a TV; a escolha em Ajustes vale mais.
    let ch = t.a.cur_chan().unwrap().clone();
    assert!(t.a.live_urls(&ch)[0].ends_with(".m3u8"));
    let old = std::mem::replace(&mut t.a.media, Box::new({
        let mut s = Sim::new(9.0);
        s.ts = true;
        s
    }));
    assert!(t.a.live_urls(&ch)[0].ends_with(".ts"));
    t.a.st.set("iptv_default_player", json!("hls"));
    assert!(t.a.live_urls(&ch)[0].ends_with(".m3u8"));
    t.a.st.remove("iptv_default_player");
    t.a.media = old;
    // guia: prévia, tela cheia sem reabrir, troca de canal e volta
    t.a.open_guide();
    t.until("prévia", |a| a.media.history().iter().any(|l| l.contains("live")));
    t.wait(1.0);
    let n = |t: &T| t.a.media.history().iter().filter(|l| l.starts_with("open")).count();
    let before = n(&t);
    t.k(&[Ok]);
    assert!(t.a.player.is_some());
    assert_eq!(n(&t), before, "tela cheia usa o mesmo vídeo");
    // Another channel: one press is enough.
    t.k(&[Back, Down, Ok]);
    assert_eq!(t.pl().channel().unwrap().name, "Canal 2");
    assert_eq!(n(&t), before + 1);
    t.wait(1.0);
    t.k(&[Back, Up, Ok]);
    t.wait(1.0);
    let before = before + 2;
    assert_eq!(n(&t), before);
    t.k(&[Down]);
    t.wait(1.0);
    assert_eq!(t.pl().channel().unwrap().name, "Canal 2");
    t.k(&[Back]);
    match t.a.pages.last() {
        Some(Page::Guide(g)) => assert_eq!((g.cur, g.on.as_ref().unwrap().name.as_str()), (1, "Canal 2")),
        _ => panic!(),
    }
    assert_eq!(n(&t), before + 1);
    t.k(&[Stop]);
    // multiview: quatro janelas, um só som
    t.k(&[Blue]);
    t.wait(12.0);
    let h = t.a.media.history();
    assert_eq!(h.iter().rev().take_while(|l| !l.starts_with("close")).filter(|l| l.starts_with("open") && !l.contains("mudo")).count(), 1, "{h:?}");
    t.k(&[Back]);
    assert!(t.a.pages.is_empty());
}
#[test]
fn replay_toca_programa_passado() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    t.a.open_replay();
    t.k(&[Ok, Down, Ok]);
    t.until("gravações", |a| matches!(a.pages.last(), Some(Page::Replay(r)) if r.cur.is_some()));
    t.wait(0.5);
    std::thread::sleep(Duration::from_millis(200));
    t.wait(0.5);
    t.k(&[Ok]);
    assert!(t.a.player.is_some(), "{}", t.see());
    assert_eq!(t.pl().m.kind, "catchup");
    t.wait(20.0);
    t.k(&[Stop]);
    assert!(t.a.st.get("vod_progress").is_none(), "Replay não entra em Continuar assistindo");
}
#[test]
fn erro_de_video_tenta_de_novo_e_explica() {
    let mut t = start();
    t.step(0.1);
    t.a.play(lib::Meta { kind: "movie".into(), id: "ruim".into(), ext: "mp4".into(), name: "X".into(), ..Default::default() }, 300.0, String::new());
    t.wait(5.0);
    assert!(matches!(t.pl().state, State::Failed(_)));
    assert!(t.see().contains("try again"));
    t.k(&[Back]);
    assert!(t.a.player.is_none());
}
#[test]
fn servidor_fora_do_ar() {
    let mut t = start();
    t.down.store(true, Ordering::Relaxed);
    t.step(0.1);
    t.a.open_tab(2);
    t.until("aviso", |a| !a.home.status.is_empty() && !a.home.status.starts_with("Carregando"));
    t.k(&[Down, Down, Up, Back]);
    assert_eq!(t.a.home.tab, 0);
}
#[test]
fn canal_que_cai_ou_vem_vazio() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    // Lista M3U: tenta também o TS, sem perder o que vem depois do "?".
    let mut c = t.a.cur_chan().unwrap().clone();
    c.url = "http://x/live/9.m3u8?a=1".into();
    assert_eq!(t.a.live_urls(&c), ["http://x/live/9.m3u8?a=1", "http://x/live/9.ts?a=1"]);
    c.url = "http://x/9.mpd".into();
    assert_eq!(t.a.live_urls(&c).len(), 1);
    let opens = |t: &T| t.a.media.history().iter().filter(|l| l.starts_with("open")).count();
    // Caiu depois de tocar: reabre e volta.
    t.k(&[Ok]);
    t.wait(1.0);
    assert!(t.pl().state == State::Playing);
    let n = opens(&t);
    t.a.player_event(0, Ev::Ended);
    t.wait(3.0);
    assert!(opens(&t) == n + 1 && t.pl().state == State::Playing);
    // Vazio desde o começo: depois das tentativas, avisa.
    for _ in 0..3 {
        let p = t.a.player.as_mut().unwrap();
        // As a channel that never showed a picture.
        (p.state, p.aired) = (State::Loading, false);
        t.a.player_event(0, Ev::Ended)
    }
    assert!(matches!(t.pl().state, State::Failed(_)));
    t.k(&[Back]);
    // Prévia do guia também volta.
    t.a.open_guide();
    t.wait(2.0);
    let n = opens(&t);
    t.a.page_event(0, Ev::Ended);
    t.wait(1.5);
    assert_eq!(opens(&t), n + 1);
}
#[test]
fn a_channel_that_drops_keeps_trying_on_the_same_format() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    t.k(&[Ok]);
    t.wait(1.0);
    let ui = t.pl().ui;
    assert!(t.pl().aired && t.pl().urls.len() == 2);
    // One error after playing: same address, and it comes back.
    t.a.player_event(0, Ev::Error("x".into()));
    assert!(t.pl().state == State::Loading && t.pl().ui == ui);
    t.wait(1.5);
    assert!(t.pl().state == State::Playing && t.pl().ui == ui && t.pl().drops == 1);
    // A steady run starts the count over.
    t.wait(31.0);
    t.a.player_event(0, Ev::Ended);
    assert_eq!(t.pl().drops, 1);
    // A long outage: waits grow, the other format gets a turn, and it finally says so.
    for n in 2..=8 {
        let p = t.a.player.as_mut().unwrap();
        p.since = 0.0;
        t.a.player_event(0, Ev::Error("x".into()));
        assert!(t.pl().state == State::Loading && t.pl().drops == n);
        assert_eq!(t.pl().ui == ui, n < 4 || n % 2 == 1);
    }
    t.a.player.as_mut().unwrap().since = 0.0;
    t.a.player_event(0, Ev::Error("x".into()));
    assert!(matches!(t.pl().state, State::Failed(_)));
}
#[test]
fn green_opens_the_guide_from_live() {
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    t.k(&[Green]);
    assert!(matches!(t.a.pages.last(), Some(crate::ui::Page::Guide(_))));
}
#[test]
fn a_fresh_launch_opens_the_guide() {
    let guide = |a: &App| matches!(a.pages.last(), Some(crate::ui::Page::Guide(_)));
    let mut t = start();
    t.a.open_start();
    t.until("guide", guide);
    t.k(&[Stop]);
    assert!(t.a.pages.is_empty() && t.a.home.tab == 1, "Stop leaves the guide for Live");
    // Moving on while the channels load cancels it.
    let mut t = start();
    t.a.open_start();
    t.a.open_tab(2);
    t.wait(1.0);
    assert!(t.a.pages.is_empty() && t.a.home.tab == 2);
    // No playlist yet: Home, with its set up button.
    let mut t = boot(temp(), Arc::new(AtomicBool::new(false)), "");
    t.a.open_start();
    t.wait(0.5);
    assert!(t.a.pages.is_empty() && t.a.home.tab == 0);
}
#[test]
fn the_guide_fills_ahead_and_survives_a_restart() {
    let mut t = start();
    t.a.open_start();
    t.until("all 60 channels without scrolling", |a| (1..=60).all(|i| a.epg_of(&i.to_string()).is_some_and(|g| !g.is_empty())));
    t.wait(6.0);
    let st = t.a.st.clone();
    t.until("saved", |a| a.st.cache_get(&format!("iptv_guide_v1:{}", a.scope()), 60_000).is_some());
    // The server is down on the next launch: the saved guide is there from the first frame.
    let t = boot(st, Arc::new(AtomicBool::new(false)), "");
    assert!((1..=60).all(|i| t.a.epg_of(&i.to_string()).is_some_and(|g| !g.is_empty())));
}
#[test]
fn clicking_a_show_plays_it_full_screen() {
    let mut t = start();
    t.a.open_start();
    t.until("guide", |a| a.epg_of("5").is_some());
    t.wait(1.0);
    // Fifth row, in the timeline. Hovering must not scroll the list away from the pointer.
    for x in [900.0, 910.0, 920.0] {
        t.see();
        t.a.pointer(&t.d, x, 382.0 + 80.0 * 4.0 + 36.0, false);
    }
    t.see();
    t.a.pointer(&t.d, 920.0, 382.0 + 80.0 * 4.0 + 36.0, true);
    assert_eq!(t.pl().channel().unwrap().name, "Canal 5");
}
#[test]
fn the_preview_goes_full_screen_while_it_loads() {
    let mut t = start();
    t.a.open_start();
    t.until("guide", |a| a.epg_of("5").is_some());
    t.wait(1.0);
    let opens = |t: &T| t.a.media.history().iter().filter(|l| l.starts_with("open")).count();
    let n = opens(&t);
    t.a.page_event(0, Ev::Buffering(true));
    t.see();
    t.a.pointer(&t.d, 300.0, 180.0, true);
    // Full screen at once, on the stream that was already opening.
    assert!(t.a.player.is_some() && t.pl().state == State::Loading);
    t.wait(0.5);
    assert!(t.pl().state == State::Playing && t.pl().aired);
    assert_eq!(opens(&t), n);
}
#[test]
fn the_guide_starts_over_after_the_last_channel() {
    let mut t = start();
    t.a.open_start();
    t.until("guide", |a| a.epg_of("5").is_some());
    t.wait(1.0);
    let at = |t: &T| match t.a.pages.last() {
        Some(crate::ui::Page::Guide(g)) => (g.y, g.cur),
        _ => panic!("no guide"),
    };
    let last = t.a.home.chans.len() - 1;
    assert_eq!(at(&t), (1, 0));
    for i in 1..=last {
        t.k(&[Down]);
        assert_eq!(at(&t), (1, i));
    }
    t.k(&[Down]);
    assert_eq!(at(&t), (1, 0));
    // The page buttons stop at each end first, then wrap.
    t.k(&[ChUp]);
    assert_eq!(at(&t), (1, last));
    t.k(&[ChUp, ChDown]);
    assert_eq!(at(&t), (1, last));
    t.k(&[ChDown]);
    assert_eq!(at(&t), (1, 0));
    // Up from the first channel still reaches the buttons above the list.
    t.k(&[Up]);
    assert_eq!(at(&t).0, 0);
    t.see();
}
#[test]
fn back_in_the_guide_returns_to_the_channel() {
    let mut t = start();
    t.a.open_start();
    t.until("guide", |a| a.epg_of("5").is_some());
    t.wait(1.0);
    let opens = |t: &T| t.a.media.history().iter().filter(|l| l.starts_with("open")).count();
    t.k(&[Down, Ok]);
    t.wait(1.0);
    let n = opens(&t);
    // Browsing to another channel does not change what Back returns to, and nothing reopens.
    t.k(&[Back, Down, Down, Back]);
    assert_eq!(t.pl().channel().unwrap().name, "Canal 2");
    // Also from the buttons above the list.
    t.k(&[Back, Up, Up, Back]);
    assert_eq!(t.pl().channel().unwrap().name, "Canal 2");
    assert_eq!(opens(&t), n);
    // The last button goes to the app's home screen and stops the video.
    t.k(&[Back, Up, Up]);
    t.k(&[Right; 9]);
    t.see();
    t.k(&[Ok]);
    assert!(t.a.player.is_none() && t.a.pages.is_empty() && t.a.home.tab == 0);
    assert!(t.a.media.history().last().unwrap().starts_with("close"));
}
#[test]
fn ok_pula_a_abertura_logo_ao_entrar() {
    let mut t = start();
    t.play_t9e2();
    let m = t.pl().m.clone();
    crate::skip::set_fix(&t.a.st, &m, 0, "start", 0.0, true);
    crate::skip::set_fix(&t.a.st, &m, 0, "end", 90.0, true);
    t.k(&[Stop, Ok]);
    t.until("vídeo", |a| a.player.as_ref().is_some_and(|p| p.state == State::Playing && !p.segs.is_empty()));
    t.wait(0.3);
    // Os controles ainda estão na tela, e o OK já é do botão de pular.
    assert!(t.pl().osd_on(t.t) && t.see().contains("Skip intro"));
    assert_eq!(t.pl().focus, F::Skip);
    t.k(&[Ok]);
    t.wait(1.0);
    assert!((t.pl().pos - 90.0).abs() < 4.0 && t.pl().state == State::Playing, "{}", t.pl().pos);
    assert_eq!(t.pl().focus, F::Play);
}
#[test]
fn lista_de_episodios_tenta_de_novo_sozinha() {
    let n = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let m = n.clone();
    let url = crate::net::fake(move |p, _| match p {
        _ if p.contains("get_series_info") && m.fetch_add(1, Ordering::Relaxed) < 2 => (503, String::new()),
        _ if p.contains("player_api") => (200, api(p).to_string()),
        _ => (404, String::new()),
    });
    let mut t = boot(temp(), Arc::new(AtomicBool::new(false)), &url);
    t.a.link(r#"{"action":"play_series","series_id":"24","title":"Mar Aberto"}"#);
    let end = std::time::Instant::now() + Duration::from_secs(8);
    while !matches!(t.a.pages.last(), Some(Page::Detail(d)) if d.series.is_some()) {
        assert!(std::time::Instant::now() < end && !t.see().contains("Couldn't"), "{}", t.see());
        std::thread::sleep(Duration::from_millis(20));
        t.step(0.02)
    }
    assert!(n.load(Ordering::Relaxed) >= 3);
}
#[test]
fn episodios_vistos_aparecem_na_lista() {
    let mut t = start();
    let ep = |id: &str, n| lib::Meta { kind: "episode".into(), id: id.into(), series_id: "24".into(), season: 9, episode: n, ..Default::default() };
    lib::save_progress(&t.a.st, &ep("903", 3), 1425.0, 1430.0, false, None);
    lib::save_progress(&t.a.st, &ep("910", 10), 754.0, 1430.0, false, None);
    lib::save_progress(&t.a.st, &ep("901", 1), 60.0, 1430.0, false, None);
    t.open_show();
    let s = t.see();
    assert!(s.contains("Watched") && s.contains("Stopped at 12:34") && s.contains("Stopped at 1:00"), "{s}");
    assert!(s.contains("Furthest: season 9, episode 10, stopped at 12:34"), "{s}");
}
#[test]
fn voltar_do_canal_vai_para_onde_o_amarelo_foi_apertado() {
    // Aqui dentro: a mesma aba, a mesma linha e o mesmo item.
    let mut t = start();
    t.a.st.set("iptv_favorites", json!([]));
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    for n in 0..3 {
        t.k(&[Red, Down]);
        assert_eq!(lib::fav_channels(&t.a.st, &t.a.home.live.clone().unwrap().chans).len(), n + 1);
    }
    t.k(&[Down, Down]);
    let here = |t: &T| (t.a.home.tab, t.a.home.y, t.a.home.x, t.a.home.chan, t.a.home.mode.clone());
    for tab in [1, 2, 0] {
        if tab != 1 {
            t.a.open_tab(tab);
            t.wait(0.3);
            std::thread::sleep(Duration::from_millis(100));
            t.wait(0.3);
            t.k(&[Down]);
        }
        let was = here(&t);
        t.k(&[Yellow]);
        t.until("canal favorito", |a| a.player.is_some());
        t.wait(8.0);
        t.k(&[Back]);
        assert!(t.a.player.is_none() && !t.a.quit);
        assert_eq!(here(&t), was);
    }
    // Um canal escolhido na lista volta para a lista, no canal que ficou na tela.
    let mut t = start();
    t.step(0.1);
    t.a.open_tab(1);
    t.until("canais", |a| !a.home.chans.is_empty());
    t.k(&[Ok, Down, Down]);
    t.wait(8.0);
    t.k(&[Back]);
    assert!(!t.a.quit);
    assert_eq!(t.a.home.chan, 2);
}
#[test]
fn voltar_do_canal_nao_deixa_a_tela_presa() {
    // Os canais ainda não foram carregados: é o que acontece ao abrir pelo MonsLuma.
    for tab in [0, 2, 3, 4] {
        let mut t = start();
        t.step(0.1);
        if tab > 0 {
            t.a.open_tab(tab);
        }
        t.wait(0.3);
        assert!(t.a.home.live.is_none());
        t.a.play_channel("7", "Canal 7", "http://x/7.ts");
        t.wait(8.0);
        t.a.leave_player();
        t.wait(0.3);
        assert!(t.a.player.is_none());
        assert_ne!(t.a.home.y, 9, "aba {tab}: linha que só existe no Ao vivo");
        if tab == 0 {
            anda(&mut t);
            t.k(&[Down, Up]);
            assert_eq!(t.a.home.y, 1);
        }
    }
}
fn anda(t: &mut T) {
    let at = |t: &T| (t.a.home.tab, t.a.home.y, t.a.home.x, t.a.home.chan);
    let was = at(t);
    t.k(&[Up]);
    let up = at(t);
    t.k(&[Down]);
    assert!(was != up || at(t) != was, "as setas não movem o foco: {was:?}");
}
#[test]
fn number_keys_jump_in_movies_and_series_only() {
    let mut t = start();
    t.play_t9e2();
    t.wait(1.0);
    let dur = t.pl().dur;
    t.k(&[Digit(5)]);
    t.wait(1.5);
    assert!((t.pl().pos - dur / 2.0).abs() < 5.0, "{} of {dur}", t.pl().pos);
    t.k(&[Digit(0)]);
    t.wait(1.5);
    assert!(t.pl().pos < 5.0);
}
