# Débloquer l'enregistrement des changements Rust

Les fichiers de compilation Rust (`engine/forge/target/`, plus de 60 Mo chacun) bloquent l'enregistrement. Ce sont des fichiers générés : ils se recréent avec `cargo build`, donc rien n'est à sauvegarder.

## Étapes
1. Supprimer `engine/forge/target/`.
2. Ajouter `target/` et `engine/**/target/` au `.gitignore` pour que ça ne se reproduise plus.
3. Vérifier que l'enregistrement passe (module C++, Kaggle, chaîne revue).

## Ensuite (si tu veux reprendre)
- Serveur en Go qui remplace server.mjs.
- Script de notebook Kaggle pour servir ton bot.
- Image Docker (Rust + Godot + serveur Go).
