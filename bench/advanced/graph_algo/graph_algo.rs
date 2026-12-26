use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::time::Instant;

struct TreeNode {
    val: i64,
    left: Option<Box<TreeNode>>,
    right: Option<Box<TreeNode>>,
}

fn build_tree(depth: i32, id: i64) -> Box<TreeNode> {
    if depth == 0 {
        return Box::new(TreeNode { val: id, left: None, right: None });
    }
    Box::new(TreeNode {
        val: id,
        left: Some(build_tree(depth - 1, id * 2 + 1)),
        right: Some(build_tree(depth - 1, id * 2 + 2)),
    })
}

fn sum_tree(node: &Option<Box<TreeNode>>) -> i64 {
    match node {
        None => 0,
        Some(n) => (n.val % 97) + sum_tree(&n.left) + sum_tree(&n.right),
    }
}

#[derive(Copy, Clone, PartialEq)]
struct HeapItem(f64, i32);
impl Eq for HeapItem {}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.partial_cmp(&self.0).unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn bench_graph_algo() {
    let n_verts = 250_000usize;
    let edges_per_vert = 4usize;
    let mut edge_to = vec![0i32; n_verts * edges_per_vert];
    let mut edge_w = vec![0i32; n_verts * edges_per_vert];
    let mut x: u32 = 987654321;
    for u in 0..n_verts {
        for e in 0..edges_per_vert {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = if e == 0 { ((u + 1) % n_verts) as i32 } else { ((x >> 4) % n_verts as u32) as i32 };
            edge_to[u * edges_per_vert + e] = v;
            edge_w[u * edges_per_vert + e] = 1 + (x % 1000) as i32;
        }
    }

    let t0 = Instant::now();
    let inf = 1e15f64;
    let mut best = vec![inf; n_verts];
    best[0] = 0.0;
    let mut heap = BinaryHeap::new();
    heap.push(HeapItem(0.0, 0));
    while let Some(HeapItem(d, u)) = heap.pop() {
        let ui = u as usize;
        if d > best[ui] {
            continue;
        }
        let base = ui * edges_per_vert;
        for e in 0..edges_per_vert {
            let v = edge_to[base + e] as usize;
            let nd = d + edge_w[base + e] as f64;
            if nd < best[v] {
                best[v] = nd;
                heap.push(HeapItem(nd, v as i32));
            }
        }
    }
    let mut dijkstra_check: i64 = 0;
    for &b in &best {
        if b < inf {
            dijkstra_check = (dijkstra_check + b as i64) % 1_000_000_007;
        }
    }
    let mut tree_sum: i64 = 0;
    for r in 0..5 {
        let root = Some(build_tree(18, r + 1));
        tree_sum += sum_tree(&root);
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let ops = n_verts + 5 * 524287;
    let errors = if dijkstra_check > 0 && tree_sum > 0 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"graph_algo\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"dijkstra\":{},\"tree_sum\":{}}}",
        ops, errors, elapsed_ms, ops as f64 * 1000.0 / elapsed_ms, dijkstra_check, tree_sum
    );
}


fn main() {
    bench_graph_algo();
}
