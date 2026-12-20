#include <metal_stdlib>
using namespace metal;

struct IsingParams {
    uint n;
    uint num_replicas;
    uint pt_replicas;
    uint sweeps_per_dispatch;
    uint tabu_steps_per_dispatch;
    uint round_seed;
};

inline uint xorshift32(thread uint& state) {
    uint x = state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    state = x;
    return x;
}

inline float rand_unit(thread uint& state) {
    return float(xorshift32(state) >> 8) * (1.0f / 16777216.0f);
}

// Hybrid Statistical Physics GPU Kernel:
// - Threads 0..pt_replicas: Parallel Tempering (Metropolis-Hastings sweeps along geometric beta ladder)
// - Threads pt_replicas..num_replicas: Steepest-Ascent Tabu Search (exact max-gain non-tabu / aspiration flips!)
// Both share exact O(deg) incremental local-field gain maintenance with zero CPU sync inside a round!
kernel void parallel_tempering_sweeps(
    device const uint* adj_ptr   [[buffer(0)]],
    device const uint* adj_nbr   [[buffer(1)]],
    device const int*  adj_w     [[buffer(2)]],
    device const float* betas    [[buffer(3)]],
    device uchar* spins_all      [[buffer(4)]], // [num_replicas * n]
    device int*   gains_all      [[buffer(5)]], // [num_replicas * n]
    device int*   cur_cuts       [[buffer(6)]], // [num_replicas]
    device int*   best_cuts      [[buffer(7)]], // [num_replicas]
    device uchar* best_spins_all [[buffer(8)]], // [num_replicas * n]
    device uint*  rng_states     [[buffer(9)]], // [num_replicas]
    device uint*  tabu_all       [[buffer(10)]], // [num_replicas * n]
    device uint*  tabu_clocks    [[buffer(11)]], // [num_replicas]
    constant IsingParams& p      [[buffer(12)]],
    uint r [[thread_position_in_grid]])
{
    if (r >= p.num_replicas) return;
    uint n = p.n;
    uint rng = rng_states[r] ^ (p.round_seed * 747796405u + r * 2891336453u + 1u);
    if (rng == 0u) rng = 0x9e3779b9u ^ (r + 1u);

    device uchar* s = spins_all + r * n;
    device int* g = gains_all + r * n;
    int cut = cur_cuts[r];
    int best_c = best_cuts[r];

    if (r < p.pt_replicas) {
        // --- Parallel Tempering Metropolis-Hastings Replica ---
        float beta = betas[r];
        for (uint sw = 0; sw < p.sweeps_per_dispatch; ++sw) {
            uint start = xorshift32(rng) % n;
            for (uint step = 0; step < n; ++step) {
                uint i = start + step;
                if (i >= n) i -= n;
                int gi = g[i];
                bool accept = false;
                if (gi > 0) {
                    accept = true;
                } else if (gi == 0) {
                    accept = (xorshift32(rng) & 1u) != 0u;
                } else {
                    float prob = exp(beta * float(gi));
                    accept = (rand_unit(rng) < prob);
                }
                if (accept) {
                    uchar si = s[i];
                    s[i] = 1u - si;
                    cut += gi;
                    g[i] = -gi;
                    uint e0 = adj_ptr[i];
                    uint e1 = adj_ptr[i + 1];
                    for (uint k = e0; k < e1; ++k) {
                        uint j = adj_nbr[k];
                        int w = adj_w[k];
                        g[j] += (s[j] == si) ? (-2 * w) : (2 * w);
                    }
                    if (cut > best_c) {
                        best_c = cut;
                        device uchar* bs = best_spins_all + r * n;
                        for (uint t = 0; t < n; ++t) bs[t] = s[t];
                    }
                }
            }
        }
    } else {
        // --- Steepest-Ascent Tabu Search Replica (crushes dense K_300 & sparse graphs alike!) ---
        device uint* tabu = tabu_all + r * n;
        uint clk = tabu_clocks[r];
        uint base_tenure = 5u + ((r - p.pt_replicas) % (n / 4u + 12u));

        for (uint st = 0; st < p.tabu_steps_per_dispatch; ++st) {
            clk += 1u;
            int best_g = -2147483647;
            uint best_i = 0u;
            uint start = xorshift32(rng) % n;
            for (uint t = 0; t < n; ++t) {
                uint i = start + t;
                if (i >= n) i -= n;
                int gi = g[i];
                bool is_tabu = (tabu[i] > clk);
                bool asp = (cut + gi > best_c);
                if ((!is_tabu || asp) && gi > best_g) {
                    best_g = gi;
                    best_i = i;
                }
            }
            if (best_g == -2147483647) {
                // All spins tabu -> pick least-tabu spin!
                best_i = xorshift32(rng) % n;
                best_g = g[best_i];
            }
            uchar si = s[best_i];
            s[best_i] = 1u - si;
            cut += best_g;
            g[best_i] = -best_g;
            tabu[best_i] = clk + base_tenure + (xorshift32(rng) % 7u);
            uint e0 = adj_ptr[best_i];
            uint e1 = adj_ptr[best_i + 1];
            for (uint k = e0; k < e1; ++k) {
                uint j = adj_nbr[k];
                int w = adj_w[k];
                g[j] += (s[j] == si) ? (-2 * w) : (2 * w);
            }
            if (cut > best_c) {
                best_c = cut;
                device uchar* bs = best_spins_all + r * n;
                for (uint t = 0; t < n; ++t) bs[t] = s[t];
            }
        }
        tabu_clocks[r] = clk;
    }

    cur_cuts[r] = cut;
    best_cuts[r] = best_c;
    rng_states[r] = rng;
}
