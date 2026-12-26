package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"math"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

type BenchUser struct {
	ID     int      `json:"id"`
	User   string   `json:"user"`
	Role   string   `json:"role"`
	Active bool     `json:"active"`
	Score  float64  `json:"score"`
	Tags   []string `json:"tags"`
}

func buildJsonPayload() []byte {
	var b bytes.Buffer
	b.Grow(130_000_000)
	b.WriteByte('[')
	for i := 0; i < 1_000_000; i++ {
		if i > 0 {
			b.WriteByte(',')
		}
		active := "false"
		if i%2 == 0 {
			active = "true"
		}
		fmt.Fprintf(&b, `{"id":%d,"user":"user_%d","role":"engineer","active":%s,"score":98.5,"tags":["jolt","http2","bench","perf"]}`, i, i, active)
	}
	b.WriteByte(']')
	return b.Bytes()
}

func benchJson() {
	raw := buildJsonPayload()
	const count = 1_000_000
	const iters = 1
	errors := 0
	t0 := time.Now()
	for it := 0; it < iters; it++ {
		var users []BenchUser
		if err := json.Unmarshal(raw, &users); err != nil || len(users) != count {
			errors++
			continue
		}
		var idSum int64
		for i := range users {
			idSum += int64(users[i].ID)
		}
		out, err := json.Marshal(users)
		if err != nil || idSum != 499999500000 || len(out) < 100_000_000 {
			errors++
		}
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	totalMb := float64(len(raw)*2*iters) / (1024.0 * 1024.0)
	b, _ := json.Marshal(map[string]any{
		"bench": "json", "ops": count, "errors": errors,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(totalMb * 1000.0 / elapsedMs),
		"roundtrips_s": round2(float64(iters) * 1000.0 / elapsedMs), "raw_bytes": len(raw),
	})
	fmt.Println(string(b))
}


func main() {
	benchJson()
}
