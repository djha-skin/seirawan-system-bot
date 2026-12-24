"""Optional game_specific_options hook for the lichess-bot UCI bridge.

Use only with the Seirawan System engine, which implements these UCI options.
The bridge supplies an actual Game object. Copy the function into your own
extra_game_handlers.py (or import it there) without changing other handlers.
"""
def game_specific_options(game):
    if game.speed in ('correspondence','unlimited'):
        return {}
    return {"InitialTimeMs": round(game.clock_initial.total_seconds()*1000),
            "IncrementMs": round(game.clock_increment.total_seconds()*1000)}
