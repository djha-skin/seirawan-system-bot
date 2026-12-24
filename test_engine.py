import unittest, threading
import chess
from engine import Search, evaluate, terms, MATE

class EngineTests(unittest.TestCase):
    def test_initial_symmetry(self):
        b=chess.Board()
        for mode in ('material','four-elements'):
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
        for mode in ('material','four-elements'):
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
if __name__=='__main__': unittest.main()
