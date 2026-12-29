//! "News and offers": reads the public list every half hour and keeps the owner's answers (see geeknet_core::offers).

use crate::{err, AppState, CmdResult};
use geeknet_core::offers::{Answer, OffersState, FEED_URL, MAX_FEED_BYTES};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const EVERY: Duration = Duration::from_secs(30 * 60);
const FIRST: Duration = Duration::from_secs(25);

/// Download the list as text. A plain GET with no cookies, no identifiers and no redirects.
async fn download(url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("GeekNet_Cashier")
        .build()
        .map_err(err)?;
    let mut res = client.get(url).send().await.map_err(err)?;
    if !res.status().is_success() {
        return Err(format!("HTTP {}", res.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(err)? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_FEED_BYTES {
            return Err("offers list is too large".into());
        }
    }
    String::from_utf8(body).map_err(err)
}

/// One check. A failure is noted and shown in the tab; the last good list stays.
async fn check(state: &AppState) -> CmdResult<()> {
    let got = download(FEED_URL).await;
    let now = chrono::Utc::now();
    let res = got.and_then(|json| state.store(|s| s.save_offers_feed(&json)));
    state.store(|s| s.note_offers_check(now, res.as_ref().err().map(String::as_str)))?;
    res
}

/// A new offer brings the main window up once, with the soft chime (silent on "do not disturb").
pub fn announce(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.inner.lock().map(|g| g.demo).unwrap_or(true) {
        return;
    }
    if let Ok((true, quiet)) = st.store(|s| Ok((s.take_new_offers(chrono::Utc::now())?, s.get_setting(geeknet_core::convtimer::SETTING_FABLE_QUIET)?.as_deref() == Some("1")))) {
        let _ = crate::show_main(app);
        if !quiet {
            crate::sound::play_chime();
        }
    }
    let _ = app.emit("offers-changed", ());
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST).await;
        loop {
            if let Err(e) = check(&app.state::<AppState>()).await {
                tracing::warn!("offers list: {e}");
            }
            announce(&app);
            tokio::time::sleep(EVERY).await;
        }
    });
}

#[tauri::command]
pub fn offers_state(state: State<AppState>) -> CmdResult<OffersState> {
    state.store(|s| s.offers_state(chrono::Utc::now()))
}

#[tauri::command]
pub async fn offers_refresh(state: State<'_, AppState>) -> CmdResult<()> {
    check(&state).await
}

#[tauri::command]
pub fn answer_offers(app: AppHandle, state: State<AppState>, ids: Vec<String>, answer: Answer) -> CmdResult<()> {
    state.store(|s| s.answer_offers(&ids, answer))?;
    let _ = app.emit("offers-changed", ());
    Ok(())
}

#[tauri::command]
pub fn set_offers_popup(app: AppHandle, state: State<AppState>, on: bool) -> CmdResult<()> {
    state.store(|s| s.set_offers_popup(on))?;
    let _ = app.emit("offers-changed", ());
    Ok(())
}

/// Opens an offer's page in the browser, only on a click. The page sends the id; the link comes from the checked list.
#[tauri::command]
pub fn open_offer(state: State<AppState>, id: String) -> CmdResult<()> {
    let url = state.store(|s| s.offer_link(&id))?.ok_or("אין קישור למבצע הזה")?;
    crate::biz_cmds::shell_open(&url)
}

#[cfg(test)]
mod tests {
    use super::download;
    use std::io::{Read, Write};

    /// Answers one request on 127.0.0.1 and returns what the app sent.
    fn serve(answer: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/offers.json", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = c.read(&mut buf).unwrap();
            let _ = c.write_all(&answer);
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        (url, h)
    }

    #[tokio::test]
    async fn reads_the_list_and_sends_nothing_about_the_computer() {
        let (url, h) = serve(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}".to_vec());
        assert_eq!(download(&url).await.unwrap(), "{}");
        let sent = h.join().unwrap().to_lowercase();
        let names: Vec<&str> = sent.lines().skip(1).filter_map(|l| l.split_once(':').map(|x| x.0)).collect();
        assert!(sent.starts_with("get /offers.json http/1.1") && names.iter().all(|n| ["accept", "user-agent", "host", "accept-encoding"].contains(n)), "{sent}");
    }

    #[tokio::test]
    async fn errors_redirects_and_huge_answers_are_refused() {
        let (url, _h) = serve(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_vec());
        assert_eq!(download(&url).await.unwrap_err(), "HTTP 404");
        let (url, _h) = serve(b"HTTP/1.1 302 Found\r\nlocation: https://example.com/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_vec());
        assert_eq!(download(&url).await.unwrap_err(), "HTTP 302");
        let mut big = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n".to_vec();
        big.extend(vec![b' '; super::MAX_FEED_BYTES + 10]);
        let (url, _h) = serve(big);
        assert!(download(&url).await.unwrap_err().contains("too large"));
    }
}
