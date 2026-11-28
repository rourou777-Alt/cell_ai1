# Welcome to your Lovable project

This project was built with [Lovable](https://lovable.dev).

## Build with Lovable

Open your project in the [Lovable editor](https://lovable.dev) and keep building.

- **Ship faster**: describe what you want to build and Lovable handles the code.
- **Stay in sync**: connect the project to GitHub and every change made in Lovable is committed straight to your repository.
- **Full ownership**: this code is yours. Push to your repository and your changes sync back into Lovable, ready for your next prompt.

## Development

Prefer working locally? You need Node.js and npm — [install with nvm](https://github.com/nvm-sh/nvm#installing-and-updating).

```sh
git clone <this-repository-url>
cd <repository-name>
npm i
npm run dev
```

## Built with

- TanStack Start
- TypeScript
- React
- Tailwind CSS

## Forge: local generation server

The web interface drives the Forge generator running on your own machine
(cargo and Godot are required, so generation cannot run on the hosted site).

```sh
cd engine
npm run server
```

The server listens on `http://localhost:3001`. The address is editable in the
interface under "Adresse du serveur Forge local" and is remembered in your
browser. The Rust generator, the cell simulation and the Python tools all live
in `engine/`; see `engine/README.md` for details.
