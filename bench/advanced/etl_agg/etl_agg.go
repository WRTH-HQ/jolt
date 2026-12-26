package main

import (
	"encoding/json"
	"fmt"
	"math"
	"sort"
	"strconv"
	"strings"
	"time"
)

func fmt2(v float64) float64 {
	return math.Round(v*100) / 100
}


type AggBucket struct {
	Key   string
	Count int
	Sum   float64
	Min   float64
	Max   float64
}

type EtlSummaryRow struct {
	Key   string  `json:"key"`
	Count int     `json:"count"`
	Sum   float64 `json:"sum"`
	Avg   float64 `json:"avg"`
	Min   float64 `json:"min"`
	Max   float64 `json:"max"`
}

func benchEtlAgg() {
	regions := []string{"us-east", "us-west", "eu-west", "eu-cent", "ap-east", "ap-south", "sa-east", "af-west"}
	categories := []string{"compute", "storage", "network", "database", "ml", "analytics", "security", "edge", "iot", "media"}
	const rows = 1000000
	var sb strings.Builder
	sb.Grow(rows * 38)
	var x uint32 = 42
	for i := 0; i < rows; i++ {
		if i > 0 {
			sb.WriteByte('\n')
		}
		x = x*1664525 + 1013904223
		reg := regions[i%8]
		cat := categories[(x>>8)%10]
		cents := 100 + int(x%50000)
		dollars := cents / 100
		rem := cents % 100
		status := 200
		if x%20 == 0 {
			status = 500
		}
		fmt.Fprintf(&sb, "%d,%s,%s,%d.%02d,%d", i, reg, cat, dollars, rem, status)
	}
	csv := sb.String()

	t0 := time.Now()
	splitLines := strings.Split(csv, "\n")
	groups := make(map[string]*AggBucket, 80)
	kept := 0
	for _, line := range splitLines {
		parts := strings.Split(line, ",")
		if len(parts) != 5 || parts[4] != "200" {
			continue
		}
		amt, _ := strconv.ParseFloat(parts[3], 64)
		key := parts[1] + ":" + parts[2]
		g := groups[key]
		if g == nil {
			groups[key] = &AggBucket{Key: key, Count: 1, Sum: amt, Min: amt, Max: amt}
		} else {
			g.Count++
			g.Sum += amt
			if amt < g.Min {
				g.Min = amt
			}
			if amt > g.Max {
				g.Max = amt
			}
		}
		kept++
	}
	list := make([]*AggBucket, 0, len(groups))
	for _, v := range groups {
		list = append(list, v)
	}
	sort.Slice(list, func(i, j int) bool { return list[i].Sum > list[j].Sum })
	limit := 20
	if len(list) < limit {
		limit = len(list)
	}
	top := make([]EtlSummaryRow, limit)
	for i := 0; i < limit; i++ {
		b := list[i]
		top[i] = EtlSummaryRow{
			Key:   b.Key,
			Count: b.Count,
			Sum:   fmt2(b.Sum),
			Avg:   fmt2(b.Sum / float64(b.Count)),
			Min:   b.Min,
			Max:   b.Max,
		}
	}
	report, _ := json.Marshal(top)
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	top0Sum := 0
	if len(list) > 0 {
		top0Sum = int(math.Round(list[0].Sum))
	}
	errors := 0
	if len(list) != 80 || kept != 949927 || len(report) <= 500 {
		errors = 1
	}
	fmt.Printf(`{"bench":"etl_agg","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"kept":%d,"top0_sum":%d}`+"\n",
		rows, errors, elapsedMs, float64(rows)*1000.0/elapsedMs, kept, top0Sum)
}


func main() {
	benchEtlAgg()
}
