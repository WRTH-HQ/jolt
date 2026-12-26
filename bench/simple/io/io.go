package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"os"
	"strings"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func benchIo() {
	payload := []byte(strings.Repeat("0123456789abcdef", 16384))
	path := "/tmp/jolt-bench-io-go.bin"
	const iters = 100
	errors := 0
	t0 := time.Now()
	for i := 0; i < iters; i++ {
		wf, err := os.Create(path)
		if err != nil {
			errors++
			continue
		}
		n, err := wf.Write(payload)
		wf.Close()
		if err != nil || n != len(payload) {
			errors++
			continue
		}
		rf, err := os.Open(path)
		if err != nil {
			errors++
			continue
		}
		var dst bytes.Buffer
		_, err = io.Copy(&dst, rf)
		rf.Close()
		got := dst.Bytes()
		if err != nil || len(got) != len(payload) || got[0] != payload[0] || got[len(got)-1] != payload[len(payload)-1] {
			errors++
		}
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	os.Remove(path)
	totalMb := float64(len(payload)*2*iters) / (1024.0 * 1024.0)
	b, _ := json.Marshal(map[string]any{
		"bench": "io", "ops": iters, "errors": errors,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(totalMb * 1000.0 / elapsedMs),
	})
	fmt.Println(string(b))
}


func main() {
	benchIo()
}
