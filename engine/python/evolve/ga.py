"""Minimal genetic-algorithm helpers for ranking simulation runs."""

from dataclasses import dataclass
from random import Random


@dataclass
class Genome:
    metabolism: float
    exploration: float
    cooperation: float
    fitness: float = 0.0


def select_best(population: list[Genome], count: int) -> list[Genome]:
    return sorted(population, key=lambda genome: genome.fitness, reverse=True)[:count]


def mutate(genome: Genome, rng: Random, strength: float = 0.1) -> Genome:
    return Genome(
        metabolism=genome.metabolism + rng.uniform(-strength, strength),
        exploration=genome.exploration + rng.uniform(-strength, strength),
        cooperation=genome.cooperation + rng.uniform(-strength, strength),
    )
