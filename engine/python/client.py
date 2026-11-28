"""
Contrôleur Python pour le système de cellules Rust/Bevy.

Ne nécessite AUCUNE dépendance externe : uniquement la bibliothèque standard
(socket, json, threading). Se connecte au moteur Rust (qui doit déjà tourner)
et pilote les cellules : activation, désactivation, extinction, attribution
de tâches, duplication, communication.

Utilisation :
    with CellController() as ctrl:
        ctrl.activate(0)
        ...
        ctrl.wait_for_mission(timeout=30)
"""

from __future__ import annotations

import json
import socket
import threading
import time
from typing import Any, Optional

HOST = "127.0.0.1"
PORT = 7878
CONNECT_TIMEOUT = 5.0       # secondes pour établir la connexion
LISTENER_JOIN_TIMEOUT = 1.0 # secondes pour arrêter proprement le listener


class CellController:
    """Client TCP JSON-ligne-par-ligne vers le moteur Bevy.

    Thread-safe : les commandes peuvent être envoyées depuis plusieurs threads
    (un verrou protège l'écriture). La lecture des événements est faite dans un
    thread dédié et dispatche vers `_handle_event`.
    """

    def __init__(self, host: str = HOST, port: int = PORT,
                 connect_timeout: float = CONNECT_TIMEOUT):
        print(f"Connexion à {host}:{port}...")
        try:
            self.sock = socket.create_connection((host, port), timeout=connect_timeout)
        except (ConnectionRefusedError, socket.timeout, OSError) as exc:
            raise RuntimeError(
                f"Impossible de se connecter à {host}:{port} — "
                f"le moteur Rust tourne-t-il ? ({exc})"
            ) from exc

        # Ensuite, plus de timeout sur la socket : la lecture des événements
        # peut être longue, c'est le listener qui décide quand s'arrêter.
        self.sock.settimeout(None)
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

        self.reader = self.sock.makefile("r", encoding="utf-8")
        self._send_lock = threading.Lock()
        self._closed = threading.Event()

        self.mission_complete = threading.Event()

        self._listener = threading.Thread(
            target=self._listen, name="cell-listener", daemon=True
        )
        self._listener.start()

    # ------------------------------------------------------------------
    # Cycle de vie
    # ------------------------------------------------------------------

    def close(self) -> None:
        """Ferme la connexion et arrête le thread listener (idempotent)."""
        if self._closed.is_set():
            return
        self._closed.set()

        try:
            self.sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass

        try:
            self.reader.close()
        except OSError:
            pass

        try:
            self.sock.close()
        except OSError:
            pass

        self._listener.join(timeout=LISTENER_JOIN_TIMEOUT)

    def __enter__(self) -> "CellController":
        return self

    def __exit__(self, exc_type, exc, tb) -> bool:
        self.close()
        return False  # ne pas avaler les exceptions

    @property
    def closed(self) -> bool:
        return self._closed.is_set()

    # ------------------------------------------------------------------
    # Écoute des événements (thread dédié)
    # ------------------------------------------------------------------

    def _listen(self) -> None:
        try:
            for line in self.reader:
                line = line.strip()
                if not line:
                    continue
                try:
                    event = json.loads(line)
                except json.JSONDecodeError as exc:
                    print(f"[warn] JSON invalide reçu ({exc}) : {line!r}")
                    continue
                try:
                    self._handle_event(event)
                except Exception as exc:  # noqa: BLE001 — on ne veut pas tuer le thread
                    print(f"[warn] erreur en traitant {event!r} : {exc}")
        except (OSError, ValueError):
            # Socket fermée — sortie normale
            pass
        finally:
            self._closed.set()

    def _handle_event(self, event: dict) -> None:
        kind = event.get("event")

        if kind == "cell_spawned":
            parent = event.get("parent")
            origine = f"(dupliquée depuis #{parent})" if parent is not None else "(initiale)"
            print(f"[evt] cellule #{event['id']} créée {origine}")
        elif kind == "cell_activated":
            print(f"[evt] cellule #{event['id']} activée")
        elif kind == "cell_deactivated":
            print(f"[evt] cellule #{event['id']} désactivée")
        elif kind == "cell_terminated":
            print(f"[evt] cellule #{event['id']} éteinte définitivement")
        elif kind == "task_done":
            print(f"[evt] cellule #{event['id']} avance de {event['progress_added']:.2f}")
        elif kind == "message_received":
            print(f"[evt] cellule #{event['to']} reçoit de #{event['from']} : {event['message']}")
        elif kind == "mission_complete":
            print(
                f"\n*** MISSION ACCOMPLIE — progression totale "
                f"{event['total_progress']:.1f} ***\n"
            )
            self.mission_complete.set()
        else:
            print(f"[evt] inconnu : {event}")

    # ------------------------------------------------------------------
    # Envoi de commandes
    # ------------------------------------------------------------------

    def send(self, command: dict[str, Any]) -> None:
        """Envoie une commande JSON (thread-safe). Lève si la connexion est morte."""
        if self._closed.is_set():
            raise RuntimeError("Connexion déjà fermée")

        line = (json.dumps(command, ensure_ascii=False) + "\n").encode("utf-8")
        with self._send_lock:
            try:
                self.sock.sendall(line)
            except (BrokenPipeError, ConnectionResetError, OSError) as exc:
                self._closed.set()
                raise RuntimeError(f"Envoi échoué (connexion perdue) : {exc}") from exc

    # -- API haut niveau ------------------------------------------------

    def activate(self, cell_id: int) -> None:
        self.send({"cmd": "activate", "cell_id": cell_id})

    def deactivate(self, cell_id: int) -> None:
        self.send({"cmd": "deactivate", "cell_id": cell_id})

    def terminate(self, cell_id: int) -> None:
        """Éteint définitivement la cellule (despawn côté Rust)."""
        self.send({"cmd": "terminate", "cell_id": cell_id})

    def assign_task(self, cell_id: int, weight: float) -> None:
        """Donne du travail à une cellule. Si le poids cumulé dépasse le
        seuil défini côté Rust, elle se duplique automatiquement."""
        self.send({"cmd": "assign_task", "cell_id": cell_id, "weight": weight})

    def duplicate(self, cell_id: int) -> None:
        """Demande explicite de duplication, sans tâche associée."""
        self.send({"cmd": "duplicate", "cell_id": cell_id})

    def broadcast(self, from_id: int, message: str) -> None:
        """Une cellule envoie un message à toutes les cellules actives."""
        self.send({"cmd": "broadcast", "from": from_id, "message": message})

    # -- utilitaire -----------------------------------------------------

    def wait_for_mission(self, timeout: Optional[float] = None) -> bool:
        """Bloque jusqu'à `mission_complete`, la fermeture de la connexion, ou timeout.

        Retourne True si la mission s'est terminée, False sinon.
        Lève RuntimeError si la connexion meurt avant la fin.
        """
        deadline = None if timeout is None else time.monotonic() + timeout
        while True:
            if self.mission_complete.is_set():
                return True
            if self._closed.is_set():
                if self.mission_complete.is_set():
                    return True
                raise RuntimeError("Connexion fermée par le serveur avant la fin de mission")
            remaining = None if deadline is None else deadline - time.monotonic()
            if remaining is not None and remaining <= 0:
                return False
            # Petit sleep pour ne pas busy-waiter ; le listener réveille via Event.
            self.mission_complete.wait(
                timeout=0.2 if remaining is None else min(0.2, remaining)
            )


def run_scenario(path: str) -> None:
    """Send scenario commands; the protocol does not support scenario environment overrides."""
    with open(path, encoding="utf-8") as scenario_file:
        scenario = json.load(scenario_file)
    if not isinstance(scenario, dict):
        raise ValueError("Le scénario doit être un objet JSON")
    commands = scenario.get("commands", [])
    if not isinstance(commands, list):
        raise ValueError("La clé 'commands' doit contenir une liste")

    with CellController() as controller:
        for command in commands:
            if not isinstance(command, dict):
                raise ValueError("Chaque commande du scénario doit être un objet JSON")
            controller.send(command)


# =====================================================================
# Démo
# =====================================================================

def main() -> None:
    with CellController() as controller:
        time.sleep(0.5)  # laisse Bevy terminer son setup initial

        print("\n--- Activation des 5 cellules initiales (#0 à #4) ---")
        for i in range(5):
            controller.activate(i)
            time.sleep(0.1)

        print("\n--- Distribution des tâches ---")
        controller.assign_task(0, 4.0)   # tâche normale
        controller.assign_task(1, 9.0)   # tâche lourde -> duplication auto (#5)
        controller.assign_task(2, 3.0)   # tâche normale
        controller.assign_task(3, 8.5)   # tâche lourde -> duplication auto (#6)
        controller.assign_task(4, 5.0)   # tâche normale

        time.sleep(0.5)

        print("\n--- La cellule #2 communique avec les autres cellules actives ---")
        controller.broadcast(from_id=2, message="besoin de renfort sur la tâche")

        time.sleep(0.5)

        print("\n--- Désactivation temporaire de la cellule #4 ---")
        controller.deactivate(4)

        time.sleep(0.5)

        print("\n--- Extinction définitive de la cellule #2 ---")
        controller.terminate(2)

        print("\n--- En attente de la fin de mission ---")
        try:
            ok = controller.wait_for_mission(timeout=30)
        except RuntimeError as exc:
            print(f"Connexion perdue : {exc}")
            return

        if not ok:
            print("Mission non terminée dans le délai imparti "
                  "(augmente MISSION_TARGET dans main.rs, ou vérifie les logs Rust).")
        else:
            print("Script terminé proprement. La fenêtre Bevy reste ouverte — "
                  "Ctrl+C ici n'affecte pas Rust.")


if __name__ == "__main__":
    main()