import gc


def counter(items):
    seen = []
    for x in items:
        seen.append(x)
        got = yield (x, list(seen))
        if got:
            seen.append(got)


def inner(n):
    got = yield [n]
    return [n, got]


def outer(n):
    try:
        result = yield from inner(n)
    finally:
        done.append(n)
    yield result


def handling(n):
    try:
        raise KeyError(n)
    except KeyError as e:
        yield e
        yield e.args


def shared():
    kept = [1, 2, 3]
    yield lambda: kept
    yield 0


def let_go():
    it = shared()
    ring = [it]
    ring.append(ring)
    return next(it)


def ring_of(n):
    ring = [n]
    ring.append(ring)
    return ring


def turning():
    # Each ring is held by the turn's variable and nothing else.
    for ring in map(ring_of, [1, 2, 3]):
        yield 0
        yield ring[0]


def churn():
    for _ in range(300):
        ring = [[]]
        ring[0].append(ring)


done = []
counters = [counter([i, i + 1, i + 2]) for i in range(40)]
outers = [outer(i) for i in range(40)]
handlers = [handling(i) for i in range(40)]
unstarted = [counter([i]) for i in range(40)]
readers = [let_go() for _ in range(40)]
turners = [turning() for _ in range(40)]
for g in counters + outers + handlers + turners:
    next(g)
for _ in range(3):
    churn()
    gc.collect()
print(sum(len(g.send("more")[1]) for g in counters))
print(sum(g.send(i)[1] for i, g in enumerate(outers)), len(done))
print(sum(next(g)[0] for g in handlers))
print(sum(next(g)[0] for g in unstarted))
print(sum(len(read()) for read in readers))
print(sum(next(g) for g in turners))
for g in counters + outers:
    g.close()
churn()
gc.collect()
print(len(done), [next(g, "end") for g in outers[:2]])
