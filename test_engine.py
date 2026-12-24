import unittest, threading
import chess
from engine import Search, evaluate, terms, relative_terms, space_count, development_count, king_safety, clock_budget_ms, gives_check_fast, MATE, MODES

class EngineTests(unittest.TestCase):
    def test_initial_symmetry(self):
        b=chess.Board()
        for mode in MODES:
            self.assertEqual(evaluate(b,mode),0)
    def test_material_advantage(self):
        b=chess.Board('4k3/8/8/8/8/8/4Q3/4K3 w - - 0 1')
        self.assertEqual(evaluate(b,'material'),900)
    def test_development(self):
        b=chess.Board();a=terms(b,chess.WHITE)['time']
        b.push_san('Nf3')
        self.assertGreater(terms(b,chess.WHITE)['time'],a)
    def test_doubled_pawns(self):
        a=chess.Board('4k3/8/8/8/8/2PP4/8/4K3 w - - 0 1')
        b=chess.Board('4k3/8/8/8/3P4/3P4/8/4K3 w - - 0 1')
        self.assertGreater(terms(a,chess.WHITE)['pawn_structure'],terms(b,chess.WHITE)['pawn_structure'])
    def test_mate(self):
        b=chess.Board('7k/5Q2/6K1/8/8/8/8/8 w - - 0 1')
        for mode in MODES:
            r=Search(mode,3,nodes=5000).run(b)
            self.assertGreater(r.score,MATE-1000);b.push(r.move);self.assertTrue(b.is_checkmate());b.pop()
    def test_capture_and_restore(self):
        b=chess.Board('4k3/8/8/8/3q4/8/3R4/4K3 w - - 0 1')
        old=b.fen()
        self.assertEqual(Search('material',2).run(b).move.uci(),'d2d4')
        self.assertEqual(b.fen(),old)
    def test_limited_search_returns_legal(self):
        b=chess.Board();r=Search('four-elements',8,nodes=25).run(b)
        self.assertLessEqual(r.nodes,25);self.assertIn(r.move,b.legal_moves)
    def test_mirror(self):
        b=chess.Board();b.push_san('e4');b.push_san('c5');b.push_san('Nf3')
        self.assertEqual(evaluate(b,'four-elements'),evaluate(b.mirror(),'four-elements'))
    def test_preempted_search_valid(self):
        b=chess.Board();stop=threading.Event();stop.set()
        self.assertIn(Search(stop=stop).run(b).move,b.legal_moves)
    def test_seirawan_space_example(self):
        # Reconstruct the position in Chapter 4, illustrative example 24.
        b=chess.Board('rn1qkb1r/4pp1p/3p1np1/2pP4/4P3/2N5/PP3PPP/R1BQ1KNR w - - 0 1')
        self.assertEqual(space_count(b,chess.WHITE),10)
        self.assertEqual(space_count(b,chess.BLACK),7)
        self.assertGreater(relative_terms(b,chess.WHITE)['space'],0)
    def test_relative_material_exchange(self):
        a=chess.Board('4k2q/8/8/8/8/8/P7/Q3K3 w - - 0 1')
        b=chess.Board('4k3/8/8/8/8/8/P7/4K3 w - - 0 1')
        self.assertEqual(evaluate(a,'material'),evaluate(b,'material'))
        self.assertGreater(relative_terms(b,chess.WHITE)['force'],relative_terms(a,chess.WHITE)['force'])
        self.assertLess(relative_terms(b,chess.BLACK)['force'],relative_terms(a,chess.BLACK)['force'])
    def test_time_development_not_queen_wandering(self):
        b=chess.Board()
        b.push_san('e4');b.push_san('e5');b.push_san('Nf3');b.push_san('Qh4')
        self.assertGreater(development_count(b,chess.WHITE),development_count(b,chess.BLACK))
        self.assertGreater(relative_terms(b,chess.WHITE)['time'],0)
    def test_no_development_credit_for_missing_piece(self):
        b=chess.Board();before=development_count(b,chess.WHITE)
        b.remove_piece_at(chess.G1)
        self.assertEqual(development_count(b,chess.WHITE),before)
    def test_pawn_cover_and_open_file(self):
        b=chess.Board('r3k2q/8/8/8/8/8/5PPP/5RK1 w - - 0 1')
        base=king_safety(b,chess.WHITE)
        b.push_san('g4')
        self.assertLess(king_safety(b,chess.WHITE),base)
        b.remove_piece_at(chess.G4)
        self.assertLess(king_safety(b,chess.WHITE),base-1)
    def test_king_safety_fades_in_pawn_ending(self):
        b=chess.Board('4k3/8/8/8/8/8/5PPP/6K1 w - - 0 1')
        base=king_safety(b,chess.WHITE)
        b.push_san('g4')
        self.assertEqual(king_safety(b,chess.WHITE),base)
    def test_relative_mirror_and_sign(self):
        b=chess.Board()
        for m in ('e4','c5','Nf3','d6','Bb5+','Bd7','O-O','Nc6','h3'):
            b.push_san(m)
            a=relative_terms(b,chess.WHITE);z=relative_terms(b,chess.BLACK)
            self.assertEqual(a,{k:-v for k,v in z.items()})
            self.assertEqual(evaluate(b,'five-elements'),evaluate(b.mirror(),'five-elements'))
    def test_new_mode_search_legal(self):
        b=chess.Board();r=Search('five-elements',8,nodes=200).run(b)
        self.assertIn(r.move,b.legal_moves);self.assertLessEqual(r.nodes,200)
    def test_cache_does_not_change_completed_minimax_score(self):
        b=chess.Board()
        for move in ('e4','e5','Nf3','Nc6','Bb5'):
            b.push_san(move)
        for mode in MODES:
            a=Search(mode,max_depth=3,cache=False).run(b)
            z=Search(mode,max_depth=3,cache=True).run(b)
            self.assertEqual((a.depth,a.score),(z.depth,z.score))
            self.assertIn(z.move,b.legal_moves)
    def test_static_cache_ignores_only_non_evaluation_state(self):
        b=chess.Board();s=Search('five-elements')
        expected=s.static_score(b)
        b.halfmove_clock=3;b.fullmove_number=5
        self.assertEqual(s.static_score(b),expected)
        self.assertEqual(len(s.evaluation_cache),1)
        b.push_san('Nf3');self.assertEqual(s.static_score(b),evaluate(b,'five-elements'))
        self.assertEqual(len(s.evaluation_cache),2)
    def test_terminal_draw_checked_before_cache(self):
        b=chess.Board()
        for move in ('Nf3','Nf6','Ng1','Ng8')*2:
            b.push_san(move)
        s=Search('five-elements')
        s.static_score(b)
        self.assertEqual(s.negamax(b,2,-MATE,MATE,0),0)
    def test_increment_budget(self):
        self.assertEqual(clock_budget_ms(300000,3000,1),12197)
        self.assertEqual(clock_budget_ms(300000,3000,60),4190)
        self.assertEqual(clock_budget_ms(300000,3000,61),4149)
        self.assertEqual(clock_budget_ms(600000,5000,1),23394)
        self.assertEqual(clock_budget_ms(0,3000,1),3000)
    def test_sudden_death_budget(self):
        values=[clock_budget_ms(300000,0,m) for m in range(1,1001)]
        self.assertEqual(values[0],9197)
        self.assertEqual(values[60],1149)
        self.assertEqual(values[-1],0)
        self.assertEqual(values,sorted(values,reverse=True))
        self.assertLessEqual(sum(values),270000)
    def test_clock_safety_and_explicit_limits(self):
        self.assertEqual(clock_budget_ms(300000,3000,60,remaining_ms=2000),1880)
        self.assertEqual(clock_budget_ms(300000,3000,61,remaining_ms=50),0)
        self.assertEqual(clock_budget_ms(300000,3000,1,explicit_ms=5000),5000)
        self.assertEqual(clock_budget_ms(300000,3000,1,cap_ms=2500),2500)
        self.assertEqual(clock_budget_ms(None,0,1,explicit_ms=1234),1234)
    def test_bridge_game_options(self):
        from datetime import timedelta
        from types import SimpleNamespace
        from lichess_game_options import game_specific_options
        for base,inc in ((300,3),(600,5),(300,0)):
            game=SimpleNamespace(speed='blitz',clock_initial=timedelta(seconds=base),clock_increment=timedelta(seconds=inc))
            self.assertEqual(game_specific_options(game),dict(InitialTimeMs=base*1000,IncrementMs=inc*1000))
    def test_cutoff_ordering(self):
        b=chess.Board();s=Search('five-elements');m=chess.Move.from_uci('e2e4');z=chess.Move.from_uci('d2d4')
        s.remember_cutoff(b,m,2,3)
        self.assertEqual(s.moves(b,ply=2)[0],m)
        self.assertEqual(s.moves(b,prefer=z,ply=2)[0],z)
        s.remember_cutoff(b,z,2,2)
        self.assertEqual(s.killers[2],(z,m))
        self.assertEqual(s.history[(chess.WHITE,m)],9)
    def test_captures_before_killer_quiet(self):
        b=chess.Board('4k3/8/8/8/3q4/8/3R4/4K3 w - - 0 1');s=Search();m=chess.Move.from_uci('d2d1');s.remember_cutoff(b,m,1,2)
        order=s.moves(b,ply=1)
        self.assertLess(order.index(chess.Move.from_uci('d2d4')),order.index(m))
    def test_checks_ordered_first_both_colors(self):
        b=chess.Board('4k3/8/8/8/3q4/8/3R4/4K3 w - - 0 1')
        for pos in (b,b.mirror()):
            s=Search('five-elements');ordered=s.moves(pos)
            checks=[m for m in ordered if pos.gives_check(m)]
            self.assertTrue(checks)
            self.assertEqual(ordered[:len(checks)],checks)
            quiet=next(m for m in ordered if not pos.gives_check(m))
            self.assertEqual(s.moves(pos,prefer=quiet)[0],quiet)
    def test_fast_check_detection_special_moves(self):
        positions=(('4k3/8/8/8/8/4B3/4R3/4K3 w - - 0 1','e3d4'),
                   ('5k2/8/8/8/8/8/8/4K2R w K - 0 1','e1g1'),
                   ('8/8/8/k2pP2R/8/8/8/4K3 w - d6 0 1','e5d6'),
                   ('7k/P7/8/8/8/8/8/4K3 w - - 0 1','a7a8q'))
        for fen,uci in positions:
            b=chess.Board(fen);m=chess.Move.from_uci(uci)
            self.assertIn(m,b.legal_moves);self.assertTrue(b.gives_check(m));self.assertTrue(gives_check_fast(b,m))
            for pos in (b,b.mirror()):
                before=pos.fen()
                for move in pos.legal_moves:
                    self.assertEqual(gives_check_fast(pos,move),pos.gives_check(move),(pos.fen(),move))
                self.assertEqual(pos.fen(),before)
    def test_quiescence_sees_pawn_recapture_at_horizon(self):
        b=chess.Board('6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1');before=b.fen()
        old=Search('material',max_depth=1,quiescence=False).run(b)
        new=Search('material',max_depth=1,quiescence=True).run(b)
        self.assertEqual(old.move.uci(),'e4d5')
        self.assertNotEqual(new.move,old.move)
        self.assertEqual(b.fen(),before)
    def test_checked_side_cannot_stand_pat(self):
        b=chess.Board('4k3/4Q3/8/8/8/8/8/4K3 b - - 0 1')
        self.assertTrue(b.is_check())
        s=Search('material')
        self.assertEqual(s.qsearch(b,-MATE,MATE,0),0)  # Kxe7, kings-only draw.
        self.assertGreater(s.nodes,1)
    def test_tactical_moves_capture_promotion_and_check_evasions(self):
        b=chess.Board('7k/P7/8/8/8/8/8/4K3 w - - 0 1');s=Search()
        self.assertEqual({m.promotion for m in s.tactical_moves(b,0)}, {chess.QUEEN,chess.ROOK,chess.BISHOP,chess.KNIGHT})
        b=chess.Board('4k3/4Q3/8/8/8/8/8/4K3 b - - 0 1')
        self.assertEqual(set(s.tactical_moves(b,0)),set(b.legal_moves))
        b=chess.Board('8/8/8/k2pP2R/8/8/8/4K3 w - d6 0 1');self.assertIn(chess.Move.from_uci('e5d6'),s.tactical_moves(b,0))
    def test_quiescence_shares_node_limit(self):
        b=chess.Board('6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1');before=b.fen()
        s=Search('five-elements',max_depth=8,nodes=25);r=s.run(b)
        self.assertLessEqual(r.nodes,25);self.assertGreater(s.qnodes,0);self.assertIn(r.move,b.legal_moves);self.assertEqual(b.fen(),before)
    def test_early_queen_excursion_costs_development(self):
        b=chess.Board();b.push_san('e4');b.push_san('e6');b.push_san('d4')
        a=development_count(b,chess.BLACK);b.push_san('Qh4')
        self.assertEqual(development_count(b,chess.BLACK),a-8)
        self.assertLess(relative_terms(b,chess.BLACK)['time'],0)
    def test_no_queen_penalty_when_minors_deployed(self):
        b=chess.Board('4k3/8/8/8/8/2N2N2/3QBB2/4K3 w - - 0 1')
        a=development_count(b,chess.WHITE);b.remove_piece_at(chess.D2);b.set_piece_at(chess.D1,chess.Piece(chess.QUEEN,chess.WHITE))
        self.assertEqual(development_count(b,chess.WHITE),a)
if __name__=='__main__': unittest.main()
