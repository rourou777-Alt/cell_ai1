//! Référence technique Rust/Bevy utilisée par le générateur.

pub const AIDE_RUST_BEVY: &str = r#"RÉFÉRENCE EXACTE — Bevy 0.19, unique dépendance du Cargo.toml :

Initialisation :
App::new().add_plugins(DefaultPlugins.set(WindowPlugin {
    primary_window: Some(Window {
        title: "Titre".to_string(),
        resolution: WindowResolution::new(960, 540),
        ..default()
    }),
    ..default()
}))
.add_systems(Startup, setup)
.add_systems(Update, update)
.run();
Importer `bevy::{prelude::*, window::{WindowPlugin, WindowResolution}}`.

Caméra : `commands.spawn(Camera2d);`
Sprite : `commands.spawn((Sprite::from_color(Color::srgb(0.2, 0.8, 1.0), Vec2::new(32.0, 32.0)), Transform::from_xyz(0.0, 0.0, 0.0), Joueur));`
Image locale : `commands.spawn((Sprite::from_image(asset_server.load("forge/background.jpg")), Transform::from_xyz(0.0, 0.0, -1.0)));`
Audio local en boucle : `commands.spawn((AudioPlayer::new(asset_server.load("forge/soundtrack.ogg")), PlaybackSettings::LOOP));`
Pour charger un asset, injecter `asset_server: Res<AssetServer>` au système de démarrage. Seuls les deux chemins explicitement fournis sont autorisés.
Couleurs : `Color::srgb(r, g, b)`. Pas de SpriteBundle ni Camera2dBundle.
Clavier : `Res<ButtonInput<KeyCode>>`, `pressed(KeyCode::ArrowLeft)`,
`pressed(KeyCode::ArrowRight)`, `pressed(KeyCode::KeyA)`, `pressed(KeyCode::KeyD)`,
`just_pressed(KeyCode::Space)`, `just_pressed(KeyCode::Enter)`.
Temps : `Res<Time>`, `time.delta_secs()`, `time.elapsed_secs()`.
Composants et ressources : `#[derive(Component)]`, `#[derive(Resource)]`.
IMPORTANT : `Commands` sert uniquement à créer/détruire des entités et insérer des ressources.
Il n'a pas de méthode `query`. Toute lecture ou modification d'entités se fait avec un paramètre
`Query` explicite dans la signature du système :
```
fn mettre_a_jour_objets(
    mut objets: Query<&mut Transform, With<ObjetMobile>>,
    input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
) {
    let Some(mut transform) = objets.iter_mut().next() else { return; };
    if input.pressed(KeyCode::ArrowLeft) {
        transform.translation.x -= 200.0 * time.delta_secs();
    }
}

fn nettoyer_objets_temporaires(
    mut commands: Commands,
    mut objets: Query<(Entity, &mut Transform), With<ObjetTemporaire>>,
) {
    for (entity, mut transform) in objets.iter_mut() {
        transform.translation.y -= 120.0;
        if transform.translation.y < -300.0 {
            commands.entity(entity).despawn();
        }
    }
}
```
Utiliser `iter_mut().next()` pour traiter l'absence d'entité; ne pas supposer qu'une requête
`single()` réussit. Les ressources comme `Score` se lisent avec `Res<Score>` ou se modifient avec
`ResMut<Score>`, jamais via `Query`.
HUD texte :
`Text::new("Texte")`,
`TextFont { font_size: FontSize::Px(24.0), ..default() }`,
`TextColor(Color::WHITE)`,
`Node { position_type: PositionType::Absolute, top: Val::Px(12.0), left: Val::Px(12.0), ..default() }`.
Création complète :
```
commands.spawn((
    Text::new("Progression : 0"),
    TextFont { font_size: FontSize::Px(24.0), ..default() },
    TextColor(Color::WHITE),
    Node {
        position_type: PositionType::Absolute,
        top: Val::Px(12.0),
        left: Val::Px(12.0),
        ..default()
    },
));
```
Pour modifier le HUD, utiliser `Query<&mut Text, With<Hud>>`, puis `*text = Text::new("Nouveau texte");`.
Ne jamais utiliser `TextBundle`, `TextStyle`, `Style`, `SpriteBundle`, `Camera2dBundle`,
`commands.query(...)` ou `text.sections`.
Les systèmes doivent être des fonctions non bloquantes avec paramètres `Commands`, `Res`,
`ResMut`, `Query` et `Time`. Utiliser des requêtes mutuellement compatibles; éviter de
modifier deux fois `Transform` dans des requêtes qui peuvent sélectionner les mêmes entités.
N'utiliser aucune API ancienne, méthode inventée ou dépendance supplémentaire.
Cette référence Bevy 0.19 est prioritaire sur les résultats web, qui peuvent viser une autre version."#;
