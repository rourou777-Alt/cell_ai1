"""Plot basic population, energy and fitness series with matplotlib."""

from collections.abc import Sequence


def plot_metrics(
    population: Sequence[float],
    energy: Sequence[float],
    fitness: Sequence[float],
) -> None:
    import matplotlib.pyplot as plt

    fig, axes = plt.subplots(3, 1, sharex=True)
    for axis, values, label in zip(
        axes, (population, energy, fitness), ("Population", "Energy", "Fitness")
    ):
        axis.plot(values)
        axis.set_ylabel(label)
    axes[-1].set_xlabel("Tick")
    fig.tight_layout()
    plt.show()
