import os

os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")


def main():
    from .app import App
    App().run()


if __name__ == "__main__":
    main()
