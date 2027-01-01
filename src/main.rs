use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};
use ultrazip::{Action, Device, Format, Job, Level, MIB, auth};
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Examples:\n  ultrazip create backup.rar documents photos\n  ultrazip extract backup.rar -o restored -p\n  ultrazip test backup.7z --password-stdin"
)]
struct Args {
    #[command(subcommand)]
    command: Command,
    /// Prompt for a password without echoing it
    #[arg(short, long, global = true, conflicts_with = "password_stdin")]
    password: bool,
    /// Read a password line from stdin, followed by a code line with --authenticator
    #[arg(long, global = true)]
    password_stdin: bool,
    /// Use a local authenticator code as well as the BETLOG password
    #[arg(long, global = true)]
    authenticator: bool,
    /// Number of worker threads (defaults to available logical cores)
    #[arg(short = 'j', long, global = true)]
    threads: Option<usize>,
    /// Maximum total expanded bytes for extraction and tests (default 1 TiB)
    #[arg(long, global = true)]
    max_bytes: Option<u64>,
    /// CPU or hybrid CUDA for BETLOG, or LZ4 compression
    #[arg(long, global = true, value_enum, default_value_t)]
    device: Device,
}

#[derive(Subcommand)]
enum Command {
    /// Create an archive, choosing its format from the file name
    #[command(visible_alias = "a")]
    Create {
        archive: PathBuf,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long, value_enum, default_value_t)]
        level: Level,
        /// Use 4 MiB Zstandard groups for BETLOG (CPU, requires UltraZip 0.6.0 or later)
        #[arg(long)]
        solid: bool,
        /// Create numbered RAR volumes, e.g. 100MB, 2GB or 512MiB (default unit MB)
        #[arg(long, value_name = "SIZE", value_parser = ultrazip::parse_volume_size)]
        split: Option<usize>,
    },
    /// Print the archive directory
    #[command(visible_alias = "l")]
    List { archive: PathBuf },
    /// Verify by decoding without writing any files
    #[command(visible_alias = "t")]
    Test { archive: PathBuf },
    /// Extract into a new directory (defaults to a sibling of the archive)
    #[command(visible_alias = "x")]
    Extract {
        archive: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Only extract this file or folder (repeat with exact paths from list)
        #[arg(long)]
        include: Vec<String>,
    },
    /// Show hardware and supported archive formats
    Info,
    /// Manage Windows authenticator profiles for BETLOG
    Auth {
        #[command(subcommand)]
        operation: AuthCommand,
    },
}

#[derive(Subcommand)]
enum AuthCommand {
    /// Enroll a new authenticator and show its recovery key once
    Setup,
    /// Import a saved recovery key and confirm the authenticator
    Restore,
    /// Show the active profile name without revealing secrets
    Status,
}

fn manage_auth(operation: AuthCommand) -> Result<()> {
    let current = auth::current()?;
    if matches!(operation, AuthCommand::Status) {
        match current {
            Some(id) => println!("Active authenticator profile: {}", id.label()),
            None => println!("No authenticator profile. Run ultrazip auth setup."),
        }
        return Ok(());
    }
    ensure!(
        io::stdin().is_terminal() && io::stderr().is_terminal(),
        "Run enrollment in a private interactive terminal or use the desktop app"
    );
    let enrollment = if matches!(operation, AuthCommand::Restore) {
        let key = Zeroizing::new(rpassword::prompt_password("Recovery key: ")?);
        auth::Enrollment::recover(&key)?
    } else {
        let new = auth::Enrollment::generate()?;
        eprintln!("Save this recovery key offline, separately from your archive and password.");
        eprintln!("You will need it if you lose this PC or your authenticator.");
        eprintln!("{}", new.recovery_key().as_str());
        ensure!(
            rpassword::prompt_password("Type SAVED when you have stored it: ")? == "SAVED",
            "Enrollment cancelled"
        );
        new
    };
    eprintln!("In Google Authenticator or another TOTP app, add a time-based key.");
    eprintln!("Account: UltraZip {}", enrollment.id().label());
    eprintln!("Setup key: {}", enrollment.manual_key().as_str());
    let code = Zeroizing::new(rpassword::prompt_password("Six-digit code: ")?);
    enrollment.install(&code)?;
    eprintln!(
        "Enabled {}. Clear the terminal scrollback to remove the displayed keys.",
        enrollment.id().label()
    );
    Ok(())
}

fn secret_line() -> Result<Zeroizing<String>> {
    let mut line = Zeroizing::new(String::new());
    io::stdin().read_line(&mut line)?;
    while line.ends_with(['\r', '\n']) {
        line.pop();
    }
    Ok(line)
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut job = match args.command {
        Command::Auth { operation } => return manage_auth(operation),
        Command::Info => {
            println!(
                "UltraZip {} · {} logical CPU threads",
                env!("CARGO_PKG_VERSION"),
                ultrazip::threads()
            );
            println!(
                "CUDA (LZ4 and BETLOG): {}",
                ultrazip::cuda_device().as_deref().unwrap_or("unavailable")
            );
            println!(
                "Read and write: {}",
                Format::ALL.map(Format::suffix).join(", ")
            );
            println!("Password protection: RAR, ZIP, 7z, BETLOG");
            if cfg!(windows) {
                println!("Optional BETLOG authenticator: ultrazip auth setup");
            }
            println!("BETLOG memory window: {} MiB", ultrazip::betlog_batch_mib());
            println!(
                "Solid BETLOG: CPU, 4 MiB blocks, {} MiB window",
                ultrazip::solid_batch_mib()
            );
            return Ok(());
        }
        Command::Create {
            archive,
            inputs,
            level,
            solid,
            split,
        } => {
            let mut job = Job::new(Action::Create, inputs, Some(archive));
            job.level = level;
            job.solid = solid;
            job.volume_size = split;
            job
        }
        Command::List { archive } => Job::new(Action::List, vec![archive], None),
        Command::Test { archive } => Job::new(Action::Test, vec![archive], None),
        Command::Extract {
            archive,
            output,
            include,
        } => {
            let destination = output.unwrap_or_else(|| ultrazip::extracted_path(&archive));
            let mut job = Job::new(Action::Extract, vec![archive], Some(destination));
            job.include = include
                .iter()
                .map(|s| s.replace('\\', "/").trim_end_matches('/').to_owned())
                .collect();
            job
        }
    };
    job.device = args.device;
    if let Some(threads) = args.threads {
        job.workers = threads;
    }
    if let Some(limit) = args.max_bytes {
        job.max_bytes = limit;
    }
    let action = job.action;
    if args.password {
        job.password = Zeroizing::new(rpassword::prompt_password("Password: ")?);
        if action == Action::Create {
            let confirm = Zeroizing::new(rpassword::prompt_password("Repeat password: ")?);
            ensure!(confirm == job.password, "The passwords did not match");
        }
    } else if args.password_stdin {
        job.password = secret_line()?;
    }
    ensure!(
        !(args.password || args.password_stdin) || !job.password.is_empty(),
        "Password must not be empty"
    );
    if args.authenticator {
        ensure!(
            !job.password.is_empty(),
            "Use -p or --password-stdin with --authenticator"
        );
        let code = if args.password_stdin {
            secret_line()?
        } else {
            Zeroizing::new(rpassword::prompt_password(
                "Six-digit authenticator code: ",
            )?)
        };
        ensure!(!code.is_empty(), "Missing authenticator code");
        job.authenticator = Some(code);
    }
    let selected = !job.include.is_empty();
    let report = job.run()?;
    if action == Action::List {
        for entry in &report.entries {
            println!(
                "{:>14} {} {}{}",
                entry.size.map_or_else(|| "?".into(), |s| s.to_string()),
                if entry.encrypted { "*" } else { " " },
                entry.name,
                if entry.directory { "/" } else { "" }
            );
        }
    } else {
        let secs = report.elapsed.as_secs_f64();
        println!(
            "{} archive entries · {:.2} MiB {} · {:.2} MiB archive · {:.3} s · {:.1} MiB/s · {}",
            report.entries.len(),
            report.plain_bytes as f64 / MIB as f64,
            if selected { "selected" } else { "unpacked" },
            report.archive_bytes as f64 / MIB as f64,
            secs,
            report.plain_bytes as f64 / MIB as f64 / secs,
            if report.cuda { "CPU + CUDA" } else { "CPU" }
        );
        if !report.volumes.is_empty() {
            for path in report.volumes {
                println!("{}", path.display());
            }
        } else if let Some(output) = report.output {
            println!("{}", output.display());
        }
        if action == Action::Test {
            println!("Verification passed");
        }
    }
    Ok(())
}
