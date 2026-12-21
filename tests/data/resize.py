import os
import signal
import sys


def report(*args):
    cols, rows = os.get_terminal_size(0)
    with open(sys.argv[1], 'a') as log:
        print(rows, cols, file=log)


signal.signal(signal.SIGWINCH, report)
report()
input()
