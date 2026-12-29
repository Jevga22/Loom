"""Duplicate files within a private proof catalog before publication."""

import errno
import os
import shutil


def link_unavailable(error):
    code = getattr(error, "winerror", None)
    if code is not None:
        return code in (1, 5, 17, 50, 120, 1142, 1314)
    return error.errno in (errno.EACCES, errno.EPERM, errno.ENOTSUP,
                           errno.ENOSYS, errno.EXDEV, errno.EMLINK)


def link_or_copy(source, destination):
    try:
        os.link(source, destination)
        return
    except OSError as error:
        if not link_unavailable(error):
            raise

    with open(source, "rb") as data, open(destination, "xb") as output:
        shutil.copyfileobj(data, output)
