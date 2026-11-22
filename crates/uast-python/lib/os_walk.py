"""os.walk: each directory when the walk reaches it, over os._walk_list."""

import os


def walk(top, topdown=True, onerror=None, followlinks=False):
    # What is still to do, the next on top: a directory to list, or what
    # a bottom-up walk gives of one once those under it are done.
    stack = [os.fspath(top)]
    links_as_files = followlinks is os._walk_symlinks_as_files
    while stack:
        top = stack.pop()
        if isinstance(top, tuple):
            yield top
            continue
        try:
            dirs, nondirs, links = os._walk_list(top, links_as_files)
        except OSError as error:
            if onerror is not None:
                onerror(error)
            continue
        if topdown:
            yield top, dirs, nondirs
            # The caller has had `dirs` meanwhile: what it left there, in
            # the order it left it, is what is gone into, and whether one
            # is a link is asked now.
            for name in reversed(dirs):
                path = os.path.join(top, name)
                if followlinks or not os.path.islink(path):
                    stack.append(path)
        else:
            stack.append((top, dirs, nondirs))
            for name in reversed(dirs):
                if followlinks or name not in links:
                    stack.append(os.path.join(top, name))
