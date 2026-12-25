#!/usr/bin/env python3
"""Independent python-chess pin-aware space reference for frozen legal positions."""
import pathlib
import chess


def raw_space(board, color, restrict_pins):
    half = chess.BB_RANKS[4] | chess.BB_RANKS[5] | chess.BB_RANKS[6] | chess.BB_RANKS[7]
    if color == chess.BLACK:
        half = chess.BB_ALL ^ half
    count = rook_bonus = 0
    for square in chess.scan_forward(board.occupied_co[color]):
        attacks = int(board.attacks(square))
        if restrict_pins:
            attacks &= int(board.pin(color, square))
        count += chess.popcount(attacks & half)
        if board.piece_type_at(square) == chess.ROOK:
            file = chess.BB_FILES[chess.square_file(square)]
            if not (board.pieces_mask(chess.PAWN, color) & file) and (
                attacks & file & ~board.occupied_co[color]
            ):
                rook_bonus += 4 if board.pieces_mask(chess.PAWN, not color) & file else 8
    return count, rook_bonus


def relative_space(board, restrict_pins):
    white, wr = raw_space(board, chess.WHITE, restrict_pins)
    black, br = raw_space(board, chess.BLACK, restrict_pins)
    return round(100 * (white - black) / (white + black + 12)) + wr - br


if __name__ == "__main__":
    root = pathlib.Path(__file__).parent / "tests"
    lines = (root / "reference.tsv").read_text().splitlines()
    old = (root / "source-aligned.tsv").read_text().splitlines()
    assert len(lines) == len(old)
    output = []
    for line, frozen in zip(lines, old):
        board = chess.Board(line.split("\t")[0])
        prior = int(frozen.split(",")[2])
        assert relative_space(board, False) == prior, (board.fen(), prior)
        output.append(str(relative_space(board, True)))
    (root / "source-aligned-space-v013.tsv").write_text("\n".join(output) + "\n")
    print(f"{len(output)} positions, {sum(a != int(b.split(',')[2]) for a, b in zip(map(int, output), old))} changed space scores")
