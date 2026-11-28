import { createFileRoute } from "@tanstack/react-router";
import { useState } from "react";
import Header from "@/components/forge/Header";
import GeneratorPanel from "@/components/forge/GeneratorPanel";
import DiagnosticPanel from "@/components/forge/DiagnosticPanel";
import MemoryPanel from "@/components/forge/MemoryPanel";
import Footer from "@/components/forge/Footer";
import ServerSettings from "@/components/forge/ServerSettings";
import { defaultOptions, type GenerationOptions } from "@/components/forge/types";

export const Route = createFileRoute("/")({
  head: () => ({
    meta: [
      { title: "Forge — Générateur de jeux Rust / Bevy" },
      { name: "description", content: "Décris ton jeu, Forge le génère en Rust avec Bevy et le valide en Godot." },
      { property: "og:title", content: "Forge — Générateur de jeux Rust / Bevy" },
      { property: "og:description", content: "Décris ton jeu, Forge le génère en Rust avec Bevy et le valide en Godot." },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: Index,
});

type Tab = "generator" | "diagnostic" | "memory";

const tabs: { id: Tab; label: string }[] = [
  { id: "generator", label: "Génération" },
  { id: "diagnostic", label: "Diagnostic" },
  { id: "memory", label: "Mémoire" },
];

function Index() {
  const [tab, setTab] = useState<Tab>("generator");
  const [options, setOptions] = useState<GenerationOptions>(defaultOptions);

  return (
    <div className="forge-app">
      <Header />
      <nav className="tab-bar">
        <div className="tab-bar-inner">
          {tabs.map((t) => (
            <button
              key={t.id}
              className={`tab ${tab === t.id ? "tab-active" : ""}`}
              onClick={() => setTab(t.id)}
            >
              {t.label}
            </button>
          ))}
        </div>
      </nav>
      <ServerSettings />
      <main className="content">
        {tab === "generator" && <GeneratorPanel options={options} setOptions={setOptions} />}
        {tab === "diagnostic" && <DiagnosticPanel />}
        {tab === "memory" && <MemoryPanel />}
      </main>
      <Footer />
    </div>
  );
}
