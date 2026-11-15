import gc


class Kept:
    def __init__(self, n, before):
        self.n = n
        self.before = before
        self.names = [str(n)]


class Node:
    def __init__(self, outer):
        self.outer = outer
        self.inner = []
        self.read = lambda: self.outer
        if outer is not None:
            outer.inner.append(self)


def piece():
    root = Node(None)
    level = [root]
    count = 1
    while count < 400:
        level = [Node(node) for node in level for _ in range(3)]
        count += len(level)
    return count


kept = []
for n in range(6000):
    kept.append(Kept(n, kept[n // 2] if kept else None))
gc.collect()
before = gc.get_stats()
made = sum(piece() for _ in range(120))
after = gc.get_stats()
young, recent, full = [a["collections"] - b["collections"] for a, b in zip(after, before)]
freed = [a["collected"] - b["collected"] for a, b in zip(after, before)]
print(made, young > recent > full, sum(freed) > made * 3)
