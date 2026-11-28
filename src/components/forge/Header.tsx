export default function Header() {
  return (
    <header className="header">
      <div className="header-inner">
        <div className="logo">
          <span className="logo-mark">F</span>
          <div className="logo-text">
            <h1 className="logo-title">Forge</h1>
            <p className="logo-subtitle">Générateur de jeux Rust / Bevy</p>
          </div>
        </div>
        <div className="header-meta">
          <span className="badge">Génération locale</span>
          <span className="badge badge-alt">Bevy 0.19</span>
          <span className="badge badge-alt">Godot 4</span>
        </div>
      </div>
    </header>
  );
}
