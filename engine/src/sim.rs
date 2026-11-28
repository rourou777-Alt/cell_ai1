use crate::{
    cell::{
        brain::{self, Action},
        communication::CellMessage,
        components::{CellId, CellState, Energy, GridPosition, Workload},
        genome::Genome,
        memory::CellMemory,
        metabolism::consume_energy,
        reproduction::divide,
    },
    config::Config,
    core::{
        rng::SeededRng,
        tick::{SimulationSpeed, TickRate},
    },
    mission::{fitness::Fitness, goal::MissionGoal},
    net::{
        protocol::{encode_event, CellEvent, Command},
        server::Network,
    },
    persistence,
    world::{
        grid::{CellGrid, Coord},
        resources::ResourceNode,
        signals::PheromoneField,
    },
};
use bevy::prelude::*;
use crossbeam_channel::{Receiver, Sender};
use serde::Serialize;
use std::sync::Arc;

pub const INITIAL_POPULATION: u32 = 5;
pub const MAX_POPULATION: usize = 256;
pub const AUTO_DUPLICATE_THRESHOLD: f32 = 8.0;
const INITIAL_ENERGY: f32 = 100.0;
pub const MAX_ENERGY: f32 = 100.0;
const WORK_PER_TICK: f32 = 1.0;
const RESOURCE_PER_EXPLORER: f32 = 0.5;
const PHEROMONE_DECAY: f32 = 0.98;

#[derive(Resource)]
pub struct CommandInbox(pub Receiver<Command>);

#[derive(Resource)]
pub struct EventBus(pub Sender<Arc<str>>);

impl EventBus {
    fn emit(&self, event: CellEvent) {
        let Some(line) = encode_event(&event) else {
            warn!("could not serialize a cell event");
            return;
        };
        if self.0.send(line).is_err() {
            warn!("network event dispatcher has stopped");
        }
    }
}

#[derive(Debug, Resource)]
pub struct IdRegistry {
    next_id: u32,
}

#[derive(Debug, Resource)]
pub struct PopulationLimit(pub usize);

#[derive(Debug, Resource)]
pub struct SimulationResources {
    pub nodes: Vec<ResourceNode>,
}

#[derive(Serialize)]
struct MissionSummary {
    goal: MissionGoal,
    fitness: Fitness,
    score: f32,
}

pub struct SimulationPlugin {
    config: Config,
}

impl SimulationPlugin {
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        let config = &self.config;
        app.insert_resource(Time::<Fixed>::from_hz(config.tick_rate_hz as f64))
            .insert_resource(TickRate(config.tick_rate_hz))
            .insert_resource(SimulationSpeed(config.simulation_speed))
            .insert_resource(SeededRng::new(config.seed))
            .insert_resource(IdRegistry { next_id: 0 })
            .insert_resource(PopulationLimit(MAX_POPULATION))
            .insert_resource(MissionGoal {
                target: config.mission_target,
                progress: 0.0,
                completed: false,
            })
            .insert_resource(Fitness::default())
            .insert_resource(SimulationResources {
                nodes: vec![ResourceNode {
                    amount: 5.0,
                    capacity: 10.0,
                    regeneration_per_tick: config.resource_regeneration,
                }],
            })
            .insert_resource(PheromoneField::new(
                config.grid_width as usize,
                config.grid_height as usize,
            ))
            .insert_resource(CellGrid {
                width: config.grid_width,
                height: config.grid_height,
            })
            .add_systems(Startup, spawn_initial_cells)
            .add_systems(FixedUpdate, (process_commands, tick_simulation).chain());
    }
}

/// Keeps the network alive and installs its channels as simulation resources.
pub fn install_network(app: &mut App, network: &Network) {
    app.insert_resource(CommandInbox(network.commands.clone()))
        .insert_resource(EventBus(network.events.clone()));
}

fn spawn_initial_cells(world: &mut World) {
    let (width, height) = {
        let config = world.resource::<Config>();
        (config.grid_width, config.grid_height)
    };
    for index in 0..INITIAL_POPULATION {
        let position = GridPosition {
            x: index % width,
            y: (index / width) % height,
        };
        spawn_cell(
            world,
            None,
            Genome::default(),
            CellState::Idle,
            0.0,
            INITIAL_ENERGY,
            position,
        );
    }
}

fn spawn_cell(
    world: &mut World,
    parent: Option<u32>,
    genome: Genome,
    state: CellState,
    workload: f32,
    energy: f32,
    position: GridPosition,
) -> Option<u32> {
    let grid_position = Coord {
        x: position.x,
        y: position.y,
    };
    if !world.resource::<CellGrid>().contains(grid_position) {
        warn!("refusing to spawn a cell outside the simulation grid");
        return None;
    }

    let population = {
        let mut query = world.query::<&CellId>();
        query.iter(world).count()
    };
    if population >= world.resource::<PopulationLimit>().0 {
        warn!("maximum cell population reached; refusing to spawn a cell");
        return None;
    }

    let id = {
        let mut registry = world.resource_mut::<IdRegistry>();
        let id = registry.next_id;
        registry.next_id = registry.next_id.checked_add(1)?;
        id
    };
    let _ = world
        .spawn((
            CellId(id),
            state,
            Workload(workload),
            Energy(energy.clamp(0.0, MAX_ENERGY)),
            genome,
            position,
            CellMemory::<CellMessage>::new(32),
        ))
        .id();
    world
        .resource::<EventBus>()
        .emit(CellEvent::CellSpawned { id, parent });
    Some(id)
}

fn process_commands(world: &mut World) {
    let commands: Vec<_> = {
        let inbox = world.resource::<CommandInbox>();
        let mut commands = Vec::new();
        while let Ok(command) = inbox.0.try_recv() {
            commands.push(command);
        }
        commands
    };
    for command in commands {
        apply_command(world, command);
    }
}

fn apply_command(world: &mut World, command: Command) {
    match command {
        Command::Activate { cell_id } => set_cell_state(world, cell_id, CellState::Active),
        Command::Deactivate { cell_id } => set_cell_state(world, cell_id, CellState::Idle),
        Command::Terminate { cell_id } => {
            if let Some(entity) = find_cell(world, cell_id) {
                let _ = world.despawn(entity);
                world
                    .resource::<EventBus>()
                    .emit(CellEvent::CellTerminated { id: cell_id });
            }
        }
        Command::AssignTask { cell_id, weight } => assign_task(world, cell_id, weight),
        Command::Duplicate { cell_id } => duplicate_cell(world, cell_id),
        Command::Broadcast { from, message } => broadcast(world, from, message),
    }
}

fn find_cell(world: &mut World, id: u32) -> Option<Entity> {
    let mut query = world.query::<(Entity, &CellId)>();
    query
        .iter(world)
        .find_map(|(entity, cell_id)| (cell_id.0 == id).then_some(entity))
}

fn set_cell_state(world: &mut World, id: u32, state: CellState) {
    let Some(entity) = find_cell(world, id) else {
        return;
    };
    let previous = *world
        .get::<CellState>(entity)
        .expect("all cells have a state");
    if previous == state {
        return;
    }
    world.entity_mut(entity).insert(state);
    let event = match state {
        CellState::Idle => CellEvent::CellDeactivated { id },
        CellState::Active => CellEvent::CellActivated { id },
    };
    world.resource::<EventBus>().emit(event);
}

fn assign_task(world: &mut World, id: u32, weight: f32) {
    let Some(entity) = find_cell(world, id) else {
        return;
    };
    let total_workload = world
        .get::<Workload>(entity)
        .expect("all cells have a workload")
        .0
        + weight;
    let state = *world
        .get::<CellState>(entity)
        .expect("all cells have a state");
    let energy = world
        .get::<Energy>(entity)
        .expect("all cells have energy")
        .0;
    let position = *world
        .get::<GridPosition>(entity)
        .expect("all cells have a grid position");

    let auto_duplicate = total_workload > AUTO_DUPLICATE_THRESHOLD
        && population(world) < world.resource::<PopulationLimit>().0;
    let parent_workload = if auto_duplicate {
        total_workload * 0.5
    } else {
        total_workload
    };
    world
        .get_mut::<Workload>(entity)
        .expect("all cells have a workload")
        .0 = parent_workload;

    if auto_duplicate {
        let parent_genome = world
            .get::<Genome>(entity)
            .expect("all cells have a genome")
            .clone();
        let genome = offspring_genome(world, &parent_genome);
        let child_position = adjacent_position(world, position);
        spawn_cell(
            world,
            Some(id),
            genome,
            state,
            total_workload * 0.5,
            energy,
            child_position,
        );
    }
}

fn duplicate_cell(world: &mut World, id: u32) {
    let Some(entity) = find_cell(world, id) else {
        return;
    };
    let parent_genome = world
        .get::<Genome>(entity)
        .expect("all cells have a genome")
        .clone();
    let genome = offspring_genome(world, &parent_genome);
    let energy = world
        .get::<Energy>(entity)
        .expect("all cells have energy")
        .0;
    let position = *world
        .get::<GridPosition>(entity)
        .expect("all cells have a grid position");
    let child_position = adjacent_position(world, position);
    spawn_cell(
        world,
        Some(id),
        genome,
        CellState::Idle,
        0.0,
        energy,
        child_position,
    );
}

fn offspring_genome(world: &mut World, parent: &Genome) -> Genome {
    let mut rng = world.resource_mut::<SeededRng>();
    let (_, offspring) = divide(parent, &mut rng, 0.05);
    offspring
}

fn adjacent_position(world: &World, position: GridPosition) -> GridPosition {
    let grid = world.resource::<CellGrid>();
    let coord = Coord {
        x: position.x,
        y: position.y,
    };
    let next = grid.neighbors(coord).into_iter().next().unwrap_or(coord);
    GridPosition {
        x: next.x,
        y: next.y,
    }
}

fn population(world: &mut World) -> usize {
    let mut query = world.query::<&CellId>();
    query.iter(world).count()
}

fn broadcast(world: &mut World, from: u32, message: String) {
    if find_cell(world, from).is_none() {
        return;
    }
    let recipients: Vec<_> = {
        let mut query = world.query::<(Entity, &CellId, &CellState)>();
        query
            .iter(world)
            .filter_map(|(entity, id, state)| {
                (id.0 != from && *state == CellState::Active).then_some((entity, id.0))
            })
            .collect()
    };
    for (entity, id) in recipients {
        world
            .get_mut::<CellMemory<CellMessage>>(entity)
            .expect("all cells have memory")
            .remember(CellMessage::Custom(message.clone()));
        world
            .resource::<EventBus>()
            .emit(CellEvent::MessageReceived {
                from,
                to: id,
                message: message.clone(),
            });
    }
}

fn tick_simulation(world: &mut World) {
    let speed = world.resource::<SimulationSpeed>().0;
    let metabolism_scale = speed.max(0.0);
    let mut progressed = Vec::new();
    let mut explorers = Vec::new();
    {
        let mut query = world.query::<(
            Entity,
            &CellId,
            &mut CellState,
            &mut Energy,
            &mut Workload,
            &Genome,
        )>();
        for (entity, cell_id, mut state, mut energy, mut workload, genome) in query.iter_mut(world)
        {
            match brain::decide(*state, genome, energy.0) {
                Action::Rest => {
                    energy.0 = (energy.0 + 0.25 * metabolism_scale).min(MAX_ENERGY);
                }
                Action::Explore => {
                    if consume_energy(&mut energy, genome.metabolism * metabolism_scale) {
                        explorers.push(entity);
                    } else {
                        *state = CellState::Idle;
                    }
                }
                Action::Work => {
                    if !consume_energy(&mut energy, genome.metabolism * metabolism_scale) {
                        if *state != CellState::Idle {
                            *state = CellState::Idle;
                        }
                        continue;
                    }
                    let progress = workload.0.min(WORK_PER_TICK * metabolism_scale);
                    if progress > 0.0 {
                        workload.0 -= progress;
                        progressed.push((cell_id.0, progress));
                    }
                }
            }
        }
    }

    for node in &mut world.resource_mut::<SimulationResources>().nodes {
        node.regenerate();
    }
    world
        .resource_mut::<PheromoneField>()
        .decay(PHEROMONE_DECAY);
    for entity in explorers {
        let gathered = world
            .resource_mut::<SimulationResources>()
            .nodes
            .iter_mut()
            .map(|node| node.take(RESOURCE_PER_EXPLORER * metabolism_scale))
            .sum::<f32>();
        if let Some(mut energy) = world.get_mut::<Energy>(entity) {
            energy.0 = (energy.0 + gathered).min(MAX_ENERGY);
        }
    }

    let added_progress: f32 = progressed.iter().map(|(_, amount)| amount).sum();
    let tick_seconds = world.resource::<TickRate>().interval().as_secs_f32();
    let mission_complete = {
        let mut goal = world.resource_mut::<MissionGoal>();
        goal.progress = (goal.progress + added_progress).min(goal.target);
        if !goal.completed && goal.is_complete() {
            goal.completed = true;
            Some(goal.progress)
        } else {
            None
        }
    };
    {
        let mut fitness = world.resource_mut::<Fitness>();
        fitness.progress += added_progress;
        fitness.survival_time += tick_seconds;
        fitness.energy_efficiency += added_progress;
    }
    for (id, progress_added) in progressed {
        world
            .resource::<EventBus>()
            .emit(CellEvent::TaskDone { id, progress_added });
    }
    if let Some(total_progress) = mission_complete {
        let summary_path = world.resource::<Config>().summary_path.clone();
        if let Some(path) = summary_path {
            let fitness = *world.resource::<Fitness>();
            let summary = MissionSummary {
                goal: world.resource::<MissionGoal>().clone(),
                fitness,
                score: fitness.score(),
            };
            if let Err(error) = persistence::save(path, &summary) {
                warn!("could not save mission summary: {error}");
            }
        }
        world
            .resource::<EventBus>()
            .emit(CellEvent::MissionComplete { total_progress });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::{bounded, unbounded};
    fn simulation_world(target: f32) -> (World, Receiver<Arc<str>>) {
        let mut world = World::new();
        let (command_sender, command_receiver) = bounded(16);
        let (event_sender, event_receiver) = unbounded();
        drop(command_sender);
        let config = Config {
            mission_target: target,
            ..Config::default()
        };
        world.insert_resource(config.clone());
        world.insert_resource(CommandInbox(command_receiver));
        world.insert_resource(EventBus(event_sender));
        world.insert_resource(IdRegistry { next_id: 0 });
        world.insert_resource(PopulationLimit(MAX_POPULATION));
        world.insert_resource(SeededRng::new(config.seed));
        world.insert_resource(SimulationSpeed(1.0));
        world.insert_resource(TickRate(config.tick_rate_hz));
        world.insert_resource(MissionGoal {
            target,
            progress: 0.0,
            completed: false,
        });
        world.insert_resource(Fitness::default());
        world.insert_resource(SimulationResources {
            nodes: vec![ResourceNode {
                amount: 5.0,
                capacity: 10.0,
                regeneration_per_tick: 0.1,
            }],
        });
        world.insert_resource(PheromoneField::new(4, 4));
        world.insert_resource(CellGrid {
            width: config.grid_width,
            height: config.grid_height,
        });
        spawn_initial_cells(&mut world);
        (world, event_receiver)
    }

    #[test]
    fn starts_with_five_cells_and_emits_spawn_events() {
        let (mut world, events) = simulation_world(25.0);
        assert_eq!(population(&mut world), INITIAL_POPULATION as usize);
        assert_eq!(
            events
                .try_iter()
                .filter(|line| line.contains("\"event\":\"cell_spawned\""))
                .count(),
            INITIAL_POPULATION as usize
        );
    }

    #[test]
    fn cumulative_assignment_above_eight_automatically_duplicates() {
        let (mut world, _) = simulation_world(25.0);
        apply_command(
            &mut world,
            Command::AssignTask {
                cell_id: 0,
                weight: 5.0,
            },
        );
        assert_eq!(population(&mut world), INITIAL_POPULATION as usize);
        apply_command(
            &mut world,
            Command::AssignTask {
                cell_id: 0,
                weight: 3.0,
            },
        );
        assert_eq!(population(&mut world), INITIAL_POPULATION as usize);
        apply_command(
            &mut world,
            Command::AssignTask {
                cell_id: 0,
                weight: 0.1,
            },
        );
        assert_eq!(population(&mut world), INITIAL_POPULATION as usize + 1);
        let parent = find_cell(&mut world, 0).unwrap();
        assert!((world.get::<Workload>(parent).unwrap().0 - 4.05).abs() < f32::EPSILON);
        let child = {
            let mut query = world.query::<(&CellId, &Workload)>();
            query
                .iter(&world)
                .find_map(|(id, workload)| (id.0 == 5).then_some(workload.0))
                .unwrap()
        };
        assert!((child - 4.05).abs() < f32::EPSILON);
    }

    #[test]
    fn mission_complete_event_is_emitted_only_once() {
        let (mut world, events) = simulation_world(1.0);
        while events.try_recv().is_ok() {}
        apply_command(&mut world, Command::Activate { cell_id: 0 });
        apply_command(
            &mut world,
            Command::AssignTask {
                cell_id: 0,
                weight: 2.0,
            },
        );
        while events.try_recv().is_ok() {}

        tick_simulation(&mut world);
        tick_simulation(&mut world);
        let mission_events = events
            .try_iter()
            .filter(|line| line.contains("\"event\":\"mission_complete\""))
            .count();
        assert_eq!(mission_events, 1);
        assert!(world.resource::<MissionGoal>().completed);
        assert_eq!(world.resource::<MissionGoal>().progress, 1.0);
    }
}
