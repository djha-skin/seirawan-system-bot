// Independent OFFLINE KPK retrograde oracle, never linked to engine.
// Canonicalize pawn as White; rank reflection/color reversal covers Black.
// No 50-move/repetition limits (a theorem draw in unlimited play remains a draw).
// Promotions use known elementary KQ/KR vs K wins unless immediate capture
// or stalemate, and KN/KB vs K draws. No external tablebase or stored data.
#include <array>
#include <cassert>
#include <cstdint>
#include <iostream>
#include <queue>
#include <vector>
#include <cstdlib>
constexpr int N=64*64*64*2;
int file(int s){return s%8;} int rank(int s){return s/8;}
bool near(int a,int b){return std::abs(file(a)-file(b))<=1 && std::abs(rank(a)-rank(b))<=1;}
bool pawn_attack(int p,int b){return rank(b)==rank(p)+1 && std::abs(file(b)-file(p))==1;}
int id(int w,int p,int b,int t){return (((w*64+p)*64+b)*2+t);}
void decode(int z,int&w,int&p,int&b,int&t){t=z%2;z/=2;b=z%64;z/=64;p=z%64;w=z/64;}
// t=0 White to move, t=1 Black to move. Side not to move cannot be in check.
bool valid(int w,int p,int b,int t){return rank(p)>=1&&rank(p)<=6&&w!=p&&b!=p&&!near(w,b)&&(t||!pawn_attack(p,b));}
bool slider(int s,int q,int w,bool queen){
 if(s==q)return false; int df=file(q)-file(s),dr=rank(q)-rank(s);
 if(df&&dr&&(!queen||std::abs(df)!=std::abs(dr)))return false;
 int fs=(df>0)-(df<0),rs=(dr>0)-(dr<0);
 for(int f=file(s)+fs,r=rank(s)+rs; f!=file(q)||r!=rank(q);f+=fs,r+=rs)if(r*8+f==w)return false;
 return true;
}
// After promotion Black to move. Can capture unprotected promoted piece,
// or position is stalemate; else elementary KQ/KR vs K is winning.
bool promotion_win(int w,int q,int b,bool queen){
 if(near(b,q)&&!near(w,q))return false;
 for(int df=-1;df<=1;df++)for(int dr=-1;dr<=1;dr++){
  if(!df&&!dr)continue;int f=file(b)+df,r=rank(b)+dr;if(f<0||f>7||r<0||r>7)continue;
  int n=r*8+f;if(near(w,n))continue;if(n==q)return false;
  if(!slider(q,n,w,queen))return true;
 }
 return slider(q,b,w,queen); // checkmate, otherwise stalemate
}
int main(int argc,char**argv){
 std::vector<std::vector<int>> pred(N); std::vector<uint8_t> valid_state(N),won(N),remain(N);std::queue<int> queue;
 auto win=[&](int z){if(!won[z]){won[z]=1;queue.push(z);}};
 size_t total=0;
 for(int w=0;w<64;w++)for(int p=8;p<56;p++)for(int b=0;b<64;b++)for(int t=0;t<2;t++){
  if(!valid(w,p,b,t))continue;int z=id(w,p,b,t);valid_state[z]=1;total++;
  auto edge=[&](int nw,int np,int nb,int nt){assert(valid(nw,np,nb,nt));pred[id(nw,np,nb,nt)].push_back(z);++remain[z];};
  int king=t?b:w;
  for(int df=-1;df<=1;df++)for(int dr=-1;dr<=1;dr++){
   if(!df&&!dr)continue;int f=file(king)+df,r=rank(king)+dr;if(f<0||f>7||r<0||r>7)continue;int n=r*8+f;
   if(t){if(near(w,n)||pawn_attack(p,n))continue;if(n==p){++remain[z];continue;}edge(w,p,n,0);}
   else {if(near(b,n)||n==p)continue;edge(n,p,b,1);}
  }
  if(!t){int n=p+8;if(n!=w&&n!=b){
   if(rank(p)==6){if(promotion_win(w,n,b,true)||promotion_win(w,n,b,false))win(z);}
   else{edge(w,n,b,1);if(rank(p)==1&&p+16!=w&&p+16!=b)edge(w,p+16,b,1);}
  }}else if(remain[z]==0&&pawn_attack(p,b)){win(z);}
 }
 while(!queue.empty()){
  int child=queue.front();queue.pop();for(int par:pred[child]){if(won[par])continue;if(par%2==0)win(par);else{assert(remain[par]>0);if(--remain[par]==0)win(par);}}
 }
 size_t nw=0,front=0,corner=0,front_bad=0,corner_bad=0;
 std::array<size_t,2> front_turn{},corner_turn{}; std::array<size_t,8> front_bad_rank{}; std::array<size_t,2> front_bad_turn{}; size_t strict_front=0, strict_bad=0;
 for(int z=0;z<N;z++)if(valid_state[z]){int w,p,b,t;decode(z,w,p,b,t);nw+=won[z];
  if(b==p+8){front++;front_turn[t]++;if(rank(p)<=5 && rank(w)<rank(p)){strict_front++;strict_bad+=won[z];}if(won[z]){front_bad++;front_bad_rank[rank(p)]++;front_bad_turn[t]++;if(front_bad<6)std::cout<<"front counterexample "<<w<<' '<<p<<' '<<b<<' '<<t<<'\n';}}
  if((file(p)==0||file(p)==7)&&near(b,56+file(p))){corner++;corner_turn[t]++;if(won[z]){corner_bad++;if(corner_bad<6)std::cout<<"corner counterexample "<<w<<' '<<p<<' '<<b<<' '<<t<<'\n';}}
 }
 std::cout<<"legal canonical states "<<total<<", wins "<<nw<<", draws "<<total-nw<<"\n";
 std::cout<<"direct-front "<<front<<" (turns "<<front_turn[0]<<','<<front_turn[1]<<") false draws "<<front_bad<<'\n';
 for(int r=1;r<=6;r++)std::cout<<"front rank "<<r+1<<" counterexamples "<<front_bad_rank[r]<<"\n";
 std::cout<<"strict front pawn <=6 and king behind "<<strict_front<<" false draws "<<strict_bad<<"\n";
 std::cout<<"rook corner "<<corner<<" (turns "<<corner_turn[0]<<','<<corner_turn[1]<<") false draws "<<corner_bad<<'\n';
 // Optional diagnostic queries after complete independent solve. No per-state
 // dataset is stored or made available to the chess engine.
 if(argc>1){int w,p,b,t;while(std::cin>>w>>p>>b>>t){int z=id(w,p,b,t);assert(z>=0&&z<N&&valid_state[z]);std::cout<<"query "<<int(won[z])<<'\n';}}
 return corner_bad?1:0; // only the corner predicate is proposed; broad front is rejected
}
