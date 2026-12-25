#!/usr/bin/env python3
"""Independent Python reference for queenless home-minor development debt."""
import pathlib
import chess


def pawn_attacks(board, color):
    mask = 0
    for square in board.pieces(chess.PAWN, color):
        mask |= int(board.attacks(square))
    return mask


def home_debt(board, color):
    if board.queens or not board.pieces(chess.ROOK, color):
        return 0
    rank = 0 if color else 7
    half = sum(chess.BB_RANKS[4:]) if color else sum(chess.BB_RANKS[:4])
    unsafe = pawn_attacks(board, not color)
    debt = 0
    for file, kind in ((1, chess.KNIGHT), (6, chess.KNIGHT), (2, chess.BISHOP), (5, chess.BISHOP)):
        sq = chess.square(file, rank)
        if board.piece_at(sq) != chess.Piece(kind, color):
            continue
        usable = int(board.attacks(sq)) & ~board.occupied_co[color] & ~unsafe
        if usable & half or chess.popcount(usable) >= 4:
            continue
        debt += 1 if chess.popcount(usable) == 3 else 2
    return debt


def development_units(board, color):
    rank = 0 if color else 7
    home = chess.BB_RANKS[rank]
    own = board.occupied_co[color]
    unsafe = pawn_attacks(board, not color)
    minors = (board.knights | board.bishops) & own
    units = sum(1 + min(6, chess.popcount(int(board.attacks(sq)) & ~own & ~unsafe)) // 2
                for sq in chess.scan_forward(minors & ~home))
    if board.queens & own & ~home:
        units -= 2 * chess.popcount(minors & home)
    pawns = board.pawns & own
    pawn_rank = 1 if color else 6
    for file in (3, 4):
        if not (pawns & chess.BB_SQUARES[chess.square(file, pawn_rank)]) and pawns & chess.BB_FILES[file]:
            units += 1
    king = board.king(color)
    rooks = board.rooks & own
    if ((king == chess.square(2, rank) and rooks & chess.BB_SQUARES[chess.square(3, rank)])
        or (king == chess.square(6, rank) and rooks & chess.BB_SQUARES[chess.square(5, rank)])):
        units += 2
    if any(int(board.attacks(sq)) & rooks & home for sq in chess.scan_forward(rooks & home)):
        units += 1
    return units


def phase(board, color):
    own = board.occupied_co[color]
    return min(12, chess.popcount((board.knights | board.bishops) & own)
               + 2 * chess.popcount(board.rooks & own)
               + 4 * chess.popcount(board.queens & own))


def delta(board):
    d = development_units(board, chess.WHITE) - development_units(board, chess.BLACK)
    dp = home_debt(board, chess.WHITE) - home_debt(board, chess.BLACK)
    ph = phase(board, chess.WHITE) + phase(board, chess.BLACK)
    return round(5 * (d-dp) * ph / 24) - round(5 * d * ph / 24)


if __name__ == "__main__":
    root = pathlib.Path(__file__).parent / "tests"
    lines = (root / "reference.tsv").read_text().splitlines()
    original = (root / "source-aligned.tsv").read_text().splitlines()
    assert len(lines) == len(original)
    output = []
    for line, frozen in zip(lines, original):
        board = chess.Board(line.split("\t")[0])
        prior = int(frozen.split(",")[1])
        output.append(str(prior + delta(board)))
    (root / "source-aligned-time-v014.tsv").write_text("\n".join(output) + "\n")
    print(f"{len(output)} positions, {sum(int(a) != int(b.split(',')[1]) for a,b in zip(output,original))} changed time scores")
