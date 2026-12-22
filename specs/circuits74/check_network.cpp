// Standalone integer verifier for the 11-site relaxation. Each connected
// graph has a unique Prim traversal with ties broken by input index.
// At a split, earlier eligible edges are absent and later ones remain free.
#include <algorithm>
#include <array>
#include <cassert>
#include <cstdint>
#include <iostream>
#include <vector>

using Mask = std::uint64_t;
constexpr int N = 11, M = N * (N - 1) / 2, all = (1 << N) - 1;
struct Edge {
    int u, v, fee, forward, reverse;
};
std::array<Edge, M> edge;
std::array<Mask, all+1> crosses;
std::vector<std::pair<Mask,int>> cuts;
long long graphs, possible, cheaper;

void verify(Mask open) {
    ++graphs;
    for (auto [cross, need] : cuts)
        if (__builtin_popcountll(open & cross) < need) return;
    ++possible;
    int dist[N][N];
    for (int i=0; i<N; ++i)
        for (int j=0; j<N; ++j)
            dist[i][j] = i==j ? 0 : N;
    while (open) {
        auto e = edge[__builtin_ctzll(open)];
        dist[e.u][e.v] = dist[e.v][e.u] = 1;
        open &= open-1;
    }
    for (int k=0; k<N; ++k)
        for (int i=0; i<N; ++i)
            for (int j=0; j<N; ++j)
                dist[i][j] = std::min(dist[i][j], dist[i][k]+dist[k][j]);
    for (auto &r : dist)
        for (int d : r)
            if (d>4) return;
    ++cheaper;
}

void chords(Mask open, Mask free, int budget) {
    verify(open);
    while (free) {
        int i = __builtin_ctzll(free);
        if (edge[i].fee>budget) break;
        free &= free-1;
        chords(open | (Mask(1)<<i), free, budget-edge[i].fee);
    }
}

void grow(int sites, Mask open, Mask free, int budget) {
    if (sites==all) return chords(open, free, budget);
    // Each newly reached vertex needs a distinct entering edge.
    // Price this relaxation by the cheapest remaining incident edge.
    int left = budget;
    for (int todo = all^sites; todo; todo &= todo-1) {
        Mask incident = crosses[todo & -todo] & free;
        if (!incident) return;
        left -= edge[__builtin_ctzll(incident)].fee;
        if (left<0) return;
    }
    for (Mask options = crosses[sites]&free; options; options &= options-1) {
        int i = __builtin_ctzll(options);
        auto e = edge[i];
        if (e.fee>budget) break;
        Mask bit = Mask(1)<<i;
        free ^= bit;
        grow(sites | (1<<e.u) | (1<<e.v), open|bit, free, budget-e.fee);
    }
}

int main() {
    for (auto &e : edge) {
        if (!(std::cin >> e.u >> e.v >> e.fee >> e.forward >> e.reverse)) return 2;
        if (e.u<0 || e.v<=e.u || e.v>=N || e.fee<=0 || e.fee>10000 ||
            e.forward<0 || e.reverse<0 || e.forward>10000 || e.reverse>10000) return 2;
    }
    std::stable_sort(edge.begin(),edge.end(),[](Edge a, Edge b){return a.fee<b.fee;});
    for (int s=1;s<all;++s) {
        int x=0,y=0;
        for(int i=0;i<M;++i) {
            auto e=edge[i];
            if (!(((s>>e.u)^(s>>e.v))&1)) continue;
            crosses[s] |= Mask(1)<<i;
            bool out=(s>>e.u)&1;
            x+=out?e.forward:e.reverse;
            y+=out?e.reverse:e.forward;
        }
        int need=(std::max(x,y)+2047)/2048;
        if (s<=all/2 && need>1) cuts.emplace_back(crosses[s],need);
    }
    grow(1,0,(Mask(1)<<M)-1,20888);
    std::cout << "connected " << graphs << " capacity " << possible
              << " diameter " << cheaper << "\n";
    return cheaper || !graphs;
}
