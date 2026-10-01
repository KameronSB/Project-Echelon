"""Safe entry point: no arguments print an offline plan, never build."""
from ech_mapgen.candidate_build import main

if __name__ == '__main__':
    raise SystemExit(main())
