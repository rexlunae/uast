"""os.walk gives each directory when the walk reaches it: what the caller
does to the list of directories it was handed decides where the walk goes,
and what is made or removed meanwhile is met."""
import os, pathlib, shutil, tempfile

def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, str(e).replace(top, "TOP"))

def tree():
    d = tempfile.mkdtemp()
    for sub in ("a/x/deep", "a/y", "b", "skip/inner", "c"):
        os.makedirs(os.path.join(d, sub))
    for f in ("top.txt", "a/one.txt", "a/x/two.txt", "a/x/deep/three.txt", "skip/no.txt", "skip/inner/no2.txt", "c/four.txt"):
        with open(os.path.join(d, f), "w") as out:
            out.write(f)
    os.symlink(os.path.join(d, "a", "x"), os.path.join(d, "b", "link"))
    return d

top = tree()
def rel(p):
    return os.path.relpath(p, top).replace(os.sep, "/")

def walked(**kw):
    seen = []
    for root, dirs, files in os.walk(top, **kw):
        dirs.sort()
        seen.append((rel(root), list(dirs), sorted(files)))
    return seen

say("down", walked)
say("down follow", lambda: walked(followlinks=True))
say("up", lambda: sorted(walked(topdown=False)))
say("up follow", lambda: sorted(walked(topdown=False, followlinks=True)))

def pruned(how):
    seen = []
    for root, dirs, files in os.walk(top):
        dirs.sort()
        how(dirs)
        seen.append(rel(root))
    return seen
say("prune slice", lambda: pruned(lambda dirs: dirs.__setitem__(slice(None), [d for d in dirs if d != "skip"])))
def remove_skip(dirs):
    if "skip" in dirs:
        dirs.remove("skip")
say("prune remove", lambda: pruned(remove_skip))
say("prune all", lambda: pruned(lambda dirs: dirs.clear()))
say("reverse", lambda: pruned(lambda dirs: dirs.reverse()))
def add_missing(dirs):
    if "a" in dirs:
        dirs.append("nowhere")
say("add missing", lambda: pruned(add_missing))
def errors_of(path, **kw):
    errors = []
    seen = [rel(r) for r, d, f in os.walk(path, onerror=errors.append, **kw)]
    return seen, [(type(e).__name__, e.errno, rel(e.filename)) for e in errors]
def add_missing_reported():
    errors = []
    seen = []
    for root, dirs, files in os.walk(top, onerror=errors.append):
        dirs.sort()
        add_missing(dirs)
        seen.append(rel(root))
    return len(seen), [(type(e).__name__, rel(e.filename)) for e in errors]
say("add missing reported", add_missing_reported)
def rebound():
    seen = []
    for root, dirs, files in os.walk(top):
        dirs.sort()
        dirs = []          # rebinding the name prunes nothing
        seen.append(rel(root))
    return len(seen)
say("rebound", rebound)
def up_pruned():
    seen = []
    for root, dirs, files in os.walk(top, topdown=False):
        dirs.clear()
        seen.append(rel(root))
    return sorted(seen)
say("up pruned", up_pruned)

say("next", lambda: (lambda t: (rel(t[0]), sorted(t[1]), t[2]))(next(os.walk(top))))
say("next unpack", lambda: sorted(next(os.walk(top))[1]))
say("type", lambda: type(os.walk(top)).__name__)
say("iter is", lambda: (lambda w: iter(w) is w)(os.walk(top)))
say("missing", lambda: list(os.walk(os.path.join(top, "nope"))))
say("missing onerror", lambda: errors_of(os.path.join(top, "nope")))
say("file top", lambda: errors_of(os.path.join(top, "top.txt")))
say("file top up", lambda: errors_of(os.path.join(top, "top.txt"), topdown=False))
say("path object", lambda: [type(r).__name__ for r, d, f in os.walk(pathlib.Path(top, "c"))])
say("path object root", lambda: [rel(r) for r, d, f in os.walk(pathlib.Path(top, "c"))])
say("keywords", lambda: [rel(r) for r, d, f in os.walk(top=os.path.join(top, "c"), topdown=True, onerror=None, followlinks=False)])
say("no args", lambda: os.walk())
say("lists", lambda: [(type(d).__name__, type(f).__name__, type(t).__name__) for t in os.walk(os.path.join(top, "c")) for (r, d, f) in [t]])

def late():
    it = os.walk(top)
    first = next(it)
    first[1].sort()
    os.mkdir(os.path.join(top, "a", "late"))
    seen = [rel(r) for r, d, f in it]
    os.rmdir(os.path.join(top, "a", "late"))
    return "a/late" in seen
say("made later is seen", late)
def gone():
    it = os.walk(top)
    r, dirs, files = next(it)
    dirs.sort()
    shutil.rmtree(os.path.join(top, "skip"))
    return [rel(r) for r, d, f in (t for t in it if not t[1].sort())]
say("gone later is skipped", gone)
def stops_early():
    count = 0
    for root, dirs, files in os.walk(top):
        count += 1
        break
    return count
say("break", stops_early)
say("walk twice", lambda: (lambda w: (len(list(w)), len(list(w))))(os.walk(os.path.join(top, "c"))))
say("trailing sep", lambda: [r.replace(top, "TOP") for r, d, f in os.walk(os.path.join(top, "c") + os.sep)])
os.chdir(top)
say("relative", lambda: sorted(r for r, d, f in os.walk("a")))
say("dot", lambda: sorted(r for r, d, f in os.walk("."))[:3])
say("empty string", lambda: list(os.walk("")))
shutil.rmtree(top)
