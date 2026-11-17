use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use tinta::{config, deps, projects, server};

/// Tinta: editor LaTeX local y colaborativo.
#[derive(Parser)]
#[command(name = "tinta", version, about)]
struct Cli {
    /// Carpeta raíz de los proyectos (por defecto ~/Tinta o la del archivo de configuración).
    #[arg(long, global = true)]
    dir: Option<PathBuf>,

    /// Puerto local del servidor (por defecto 4646).
    #[arg(long, global = true)]
    port: Option<u16>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Arranca el servidor y abre el navegador.
    Open {
        /// No abrir el navegador automáticamente.
        #[arg(long)]
        no_browser: bool,
    },
    /// Crea un proyecto nuevo con una plantilla main.tex.
    New { name: String },
    /// Lista los proyectos.
    List,
    /// Muestra la configuración efectiva y dónde está el archivo de configuración.
    Config,
}

fn main() -> Result<()> {
    if let Some(code) = tinta::voice::run_worker_if_requested() {
        std::process::exit(code);
    }
    // Proceso de traducción de la biblioteca: no arranca el servidor.
    if let Some(code) = tinta::translate::run_worker_if_requested() {
        std::process::exit(code);
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "tinta=info,warn".into()),
        )
        .with_target(false)
        .init();

    let cli = Cli::parse();
    let cfg = config::Config::load(cli.dir, cli.port)?;

    match cli.command.unwrap_or(Command::Open { no_browser: false }) {
        Command::Open { no_browser } => {
            deps::check_or_explain(true)?;
            std::fs::create_dir_all(&cfg.dir)?;
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(server::run(cfg, !no_browser))
        }
        Command::New { name } => {
            std::fs::create_dir_all(&cfg.dir)?;
            let path = projects::create(&cfg.dir, &name)?;
            println!("Proyecto creado en {}", path.display());
            Ok(())
        }
        Command::List => {
            let list = projects::list(&cfg.dir)?;
            if list.is_empty() {
                println!("No hay proyectos en {}", cfg.dir.display());
            }
            for p in list {
                println!("{}", p.name);
            }
            Ok(())
        }
        Command::Config => {
            println!("Archivo de configuración: {}", config::config_file_path().map(|p| p.display().to_string()).unwrap_or_else(|| "(no disponible)".into()));
            println!("{cfg:#?}");
            Ok(())
        }
    }
}
