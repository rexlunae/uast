"""An ordinary module on the path that `moved.moves.queue` stands for."""

loaded = []


def put(item):
    loaded.append(item)
    return len(loaded)
