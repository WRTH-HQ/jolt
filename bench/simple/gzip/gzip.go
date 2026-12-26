package main

import (
	"bytes"
	"compress/gzip"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func buildGzipPayload() []byte {
	row := `{"id":123456,"user":"alice_wonder","role":"engineer","active":true,"score":98.5,"tags":["http2","ws","jolt","bench"]},` + "\n"
	var b bytes.Buffer
	b.WriteByte('[')
	for b.Len() < 65400 {
		b.WriteString(row)
	}
	b.WriteString(`{"end":true}]`)
	return b.Bytes()
}

func benchGzip() {
	raw := buildGzipPayload()
	const iters = 100
	errors := 0
	lastCompLen := 0
	tStart := time.Now()
	for i := 0; i < iters; i++ {
		var comp bytes.Buffer
		gw := gzip.NewWriter(&comp)
		gw.Write(raw)
		gw.Close()
		lastCompLen = comp.Len()
		gr, err := gzip.NewReader(&comp)
		if err != nil {
			errors++
			continue
		}
		dec, err := io.ReadAll(gr)
		gr.Close()
		if err != nil || len(dec) != len(raw) {
			errors++
		}
	}
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	totalMb := float64(len(raw)*2*iters) / (1024.0 * 1024.0)
	b, _ := json.Marshal(map[string]any{
		"bench": "gzip", "ops": iters, "errors": errors,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(totalMb * 1000.0 / elapsedMs),
		"raw_bytes": len(raw), "compressed_bytes": lastCompLen,
	})
	fmt.Println(string(b))
}


func main() {
	benchGzip()
}
