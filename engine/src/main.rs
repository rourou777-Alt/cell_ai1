mod cell;
mod config;
mod core;
mod mission;
pub mod net;
mod persistence;
pub mod render;
pub mod sim;
mod world;

use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    prelude::*,
};
use std::path::PathBuf;
use std::time::Duration;

fn main() -> AppExit {
    let mut headless = false;
    let mut config_path = PathBuf::from("assets/config.ron");
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--headless" => headless = true,
            "--config" => match arguments.next() {
                Some(path) => config_path = PathBuf::from(path),
                None => {
                    eprintln!("--config requiert un chemin");
                    return AppExit::error();
                }
            },
            "--help" | "-h" => {
                println!("Usage: cell_ai [--headless] [--config <path>]");
                return AppExit::Success;
            }
            other => {
                eprintln!("Option inconnue : {other}");
                return AppExit::error();
            }
        }
    }

    let config = match config::Config::load(&config_path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Impossible de charger {} : {error}", config_path.display());
            return AppExit::error();
        }
    };
    let network = match net::server::start_network(&config) {
        Ok(network) => network,
        Err(error) => {
            eprintln!("Impossible de démarrer le serveur réseau : {error}");
            return AppExit::error();
        }
    };
    println!("Cell AI écoute sur {}", network.local_addr());

    let mut app = App::new();
    if headless {
        app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(
            Duration::from_secs_f64(1.0 / 60.0),
        )));
    } else {
        app.add_plugins(DefaultPlugins);
    }
    app.insert_resource(config.clone());
    sim::install_network(&mut app, &network);
    app.add_plugins(sim::SimulationPlugin::new(config.clone()));
    if !headless {
        app.add_plugins(render::CellRenderPlugin);
    }
    let result = app.run();
    drop(network);
    result
}
