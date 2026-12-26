package main

import (
	"container/heap"
	"fmt"
	"time"
)

type TreeNode struct {
	Val   int
	Left  *TreeNode
	Right *TreeNode
}

func buildTree(depth, id int) *TreeNode {
	if depth == 0 {
		return &TreeNode{Val: id}
	}
	return &TreeNode{Val: id, Left: buildTree(depth-1, id*2+1), Right: buildTree(depth-1, id*2+2)}
}

func sumTree(n *TreeNode) int {
	if n == nil {
		return 0
	}
	return (n.Val % 97) + sumTree(n.Left) + sumTree(n.Right)
}

type HeapItem struct {
	d float64
	u int32
}

type MinHeap []HeapItem

func (h MinHeap) Len() int           { return len(h) }
func (h MinHeap) Less(i, j int) bool { return h[i].d < h[j].d }
func (h MinHeap) Swap(i, j int)      { h[i], h[j] = h[j], h[i] }
func (h *MinHeap) Push(x any)        { *h = append(*h, x.(HeapItem)) }
func (h *MinHeap) Pop() any {
	old := *h
	n := len(old)
	item := old[n-1]
	*h = old[:n-1]
	return item
}

func benchGraphAlgo() {
	const nVerts = 250000
	const edgesPerVert = 4
	edgeTo := make([]int32, nVerts*edgesPerVert)
	edgeW := make([]int32, nVerts*edgesPerVert)
	var x uint32 = 987654321
	for u := 0; u < nVerts; u++ {
		for e := 0; e < edgesPerVert; e++ {
			x = x*1664525 + 1013904223
			var v int32
			if e == 0 {
				v = int32((u + 1) % nVerts)
			} else {
				v = int32((x >> 4) % nVerts)
			}
			edgeTo[u*edgesPerVert+e] = v
			edgeW[u*edgesPerVert+e] = int32(1 + (x % 1000))
		}
	}

	t0 := time.Now()
	const INF = 1e15
	best := make([]float64, nVerts)
	for i := range best {
		best[i] = INF
	}
	best[0] = 0
	h := &MinHeap{{d: 0, u: 0}}
	heap.Init(h)
	for h.Len() > 0 {
		top := heap.Pop(h).(HeapItem)
		if top.d > best[top.u] {
			continue
		}
		base := int(top.u) * edgesPerVert
		for e := 0; e < edgesPerVert; e++ {
			v := edgeTo[base+e]
			nd := top.d + float64(edgeW[base+e])
			if nd < best[v] {
				best[v] = nd
				heap.Push(h, HeapItem{d: nd, u: v})
			}
		}
	}
	dijkstraCheck := int64(0)
	for i := 0; i < nVerts; i++ {
		if best[i] < INF {
			dijkstraCheck = (dijkstraCheck + int64(best[i])) % 1000000007
		}
	}
	treeSum := 0
	for r := 0; r < 5; r++ {
		root := buildTree(18, r+1)
		treeSum += sumTree(root)
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	ops := nVerts + 5*524287
	errors := 0
	if dijkstraCheck <= 0 || treeSum <= 0 {
		errors = 1
	}
	fmt.Printf(`{"bench":"graph_algo","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"dijkstra":%d,"tree_sum":%d}`+"\n",
		ops, errors, elapsedMs, float64(ops)*1000.0/elapsedMs, dijkstraCheck, treeSum)
}


func main() {
	benchGraphAlgo()
}
