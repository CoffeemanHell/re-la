#![forbid(unsafe_code)]
use re_with::waveform::{Account, WaveformConfig};
use re_with::{Config, app};
use std::time::Duration;

/// From the environment; Err names what is missing. The password is a systemd credential file, never a variable.
fn waveforms() -> Result<WaveformConfig, String> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).ok_or(format!("no {k}"));
    let dir = var("WAVEFORM_DIR")?.into();
    let user = var("NAVIDROME_USER")?;
    let file = std::path::Path::new(&var("CREDENTIALS_DIRECTORY")?).join("navidrome-password");
    let password = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let password = password.trim_end_matches(['\r', '\n']).to_string();
    let ffmpeg = var("FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = var("ANALYZE_WORKERS").ok().and_then(|w| w.parse().ok()).filter(|w| *w > 0).unwrap_or(cores);
    Ok(WaveformConfig { dir, account: Account { user, password }, ffmpeg, poll: Duration::from_secs(60), workers })
}

const HELP: &str = "\
re-la'nın sunucu tarafı: birlikte dinleme, dalga formu, ses analizi ve loudness.

Kullanım:
  re-with [komut] [seçenekler]

Komutlar:
  (yok)              Sunucuyu başlatır (systemd bunu çalıştırır)
  status [--once]    Çalışan re-with'in durumu: terminalde canlı ekran (q ya da Esc ile çıkılır);
                     --once ya da pipe ile bir kez yazar
  update [--force]   GitHub'daki en yeni sürümü kurar ve servisi yeniden başlatır (root ister);
                     --force birlikte dinleme sürerken de kurar
  help               Bu yardım

Seçenekler:
  -h, --help         Bu yardım
  -V, --version      Sürümü yazar

Ortam değişkenleri:
  NAVIDROME_URL      Navidrome adresi (varsayılan http://127.0.0.1:4533)
  LISTEN             Dinlenen adres (varsayılan 127.0.0.1:4534)
  WAVEFORM_DIR       Analiz klasörü; yoksa analiz kapalı
  NAVIDROME_USER     re-with'in kendi Navidrome kullanıcısı; parolası systemd credential'ı navidrome-password
  FFMPEG             Kullanılacak ffmpeg (varsayılan ffmpeg)
  ANALYZE_WORKERS    Aynı anda analiz edilen şarkı (varsayılan çekirdek sayısı)
  STATUS_SOCKET      status ve update'in okuduğu soket (varsayılan /run/re-with/status.sock)
";

#[derive(Debug, PartialEq, Eq)]
enum Cmd {
    Serve,
    Status { once: bool },
    Update { force: bool },
    Help,
    Version,
}

/// The command in the arguments (without the program name); Err: what is wrong with them.
fn parse(args: &[String]) -> Result<Cmd, String> {
    let (cmd, rest) = match args.split_first() {
        Some((c, rest)) if !c.starts_with('-') => (c.as_str(), rest),
        _ => ("", args),
    };
    let mut flags: Vec<&str> = rest.iter().map(String::as_str).collect();
    if cmd == "help" || flags.iter().any(|f| matches!(*f, "-h" | "--help")) {
        return Ok(Cmd::Help);
    }
    let mut take = |f: &str| flags.iter().position(|x| *x == f).map(|i| flags.remove(i)).is_some();
    let got = match cmd {
        "" if take("-V") || take("--version") => Cmd::Version,
        "" => Cmd::Serve,
        "status" => Cmd::Status { once: take("--once") },
        "update" => Cmd::Update { force: take("--force") },
        other => return Err(format!("bilinmeyen komut: {other}")),
    };
    match flags.first() {
        Some(f) => Err(format!("bilinmeyen seçenek: {f}")),
        None => Ok(got),
    }
}

fn main() -> std::process::ExitCode {
    let status_path = || std::path::PathBuf::from(std::env::var_os("STATUS_SOCKET").unwrap_or_else(|| "/run/re-with/status.sock".into()));
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        Ok(Cmd::Serve) => serve(),
        Ok(Cmd::Status { once }) => return re_with::status::client(&status_path(), once),
        Ok(Cmd::Update { force }) => return re_with::update::run(&status_path(), force),
        Ok(Cmd::Help) => print!("re-with {}\n{HELP}", re_with::VERSION),
        Ok(Cmd::Version) => println!("{}", re_with::VERSION), // bare: `re-with update` compares it
        Err(e) => {
            eprintln!("re-with: {e}\nYardım için: re-with --help");
            return std::process::ExitCode::from(2);
        }
    }
    std::process::ExitCode::SUCCESS
}

#[tokio::main]
async fn serve() {
    let navidrome = std::env::var("NAVIDROME_URL").unwrap_or_else(|_| "http://127.0.0.1:4533".into());
    let listen = std::env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1:4534".into());
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| panic!("bind {listen}: {e}"));
    eprintln!("re-with listening on {listen}, navidrome at {navidrome}");
    let waveforms = waveforms().inspect_err(|e| eprintln!("waveforms off: {e}")).ok();
    // systemd's RuntimeDirectory=re-with: /run/re-with
    let status_socket = std::env::var_os("RUNTIME_DIRECTORY").map(|d| std::path::PathBuf::from(d).join("status.sock"));
    axum::serve(listener, app(Config { navidrome, waveforms, status_socket })).await.expect("server");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &str) -> Result<Cmd, String> {
        parse(&args.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn parse_cases() {
        assert_eq!(p(""), Ok(Cmd::Serve));
        assert_eq!(p("--version"), Ok(Cmd::Version));
        assert_eq!(p("-V"), Ok(Cmd::Version));
        assert_eq!(p("status"), Ok(Cmd::Status { once: false }));
        assert_eq!(p("status --once"), Ok(Cmd::Status { once: true }));
        assert_eq!(p("update --force"), Ok(Cmd::Update { force: true }));
        for help in ["--help", "-h", "help", "help status", "status --help", "update -h"] {
            assert_eq!(p(help), Ok(Cmd::Help), "{help}");
        }
        assert_eq!(p("stauts"), Err("bilinmeyen komut: stauts".into()));
        assert_eq!(p("status --force"), Err("bilinmeyen seçenek: --force".into()));
        assert_eq!(p("--verbose"), Err("bilinmeyen seçenek: --verbose".into()));
    }
}
